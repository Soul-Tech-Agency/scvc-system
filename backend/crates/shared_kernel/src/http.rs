use axum::Json;
use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use utoipa::ToSchema;

use crate::actor::{Actor, Caller, CallerKind};
use crate::error::{DomainError, RepositoryError, UseCaseError};
use crate::value_objects::CompanyKind;

const BAD_REQUEST_MESSAGE: &str = "Requisição inválida.";
pub const INTERNAL_MESSAGE: &str = "Erro interno. Tente novamente.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

fn error_response(status: StatusCode, code: &str, message: &str, field: Option<&str>) -> Response {
    let body = ErrorBody {
        error: ErrorDetail {
            code: code.to_string(),
            message: message.to_string(),
            field: field.map(str::to_string),
        },
    };
    (status, Json(body)).into_response()
}

fn bad_request() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "bad_request",
        BAD_REQUEST_MESSAGE,
        None,
    )
}

impl IntoResponse for UseCaseError {
    fn into_response(self) -> Response {
        match self {
            UseCaseError::Domain(DomainError::Invalid { field, message }) => error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid",
                &message,
                Some(field),
            ),
            UseCaseError::Domain(DomainError::Rule { code, message }) => {
                error_response(StatusCode::UNPROCESSABLE_ENTITY, code, &message, None)
            }
            UseCaseError::Unauthenticated => error_response(
                StatusCode::UNAUTHORIZED,
                "unauthenticated",
                "Faça login para continuar.",
                None,
            ),
            UseCaseError::Forbidden(_) => error_response(
                StatusCode::FORBIDDEN,
                "forbidden",
                "Você não tem permissão para esta ação.",
                None,
            ),
            UseCaseError::NotFound(_) => error_response(
                StatusCode::NOT_FOUND,
                "not_found",
                "Registro não encontrado.",
                None,
            ),
            UseCaseError::Conflict { code, message } => {
                error_response(StatusCode::CONFLICT, code, &message, None)
            }
            UseCaseError::Gateway { service, .. } => {
                tracing::error!(service, "gateway call failed");
                error_response(
                    StatusCode::BAD_GATEWAY,
                    "gateway_error",
                    "Serviço externo indisponível. Tente novamente em instantes.",
                    None,
                )
            }
            UseCaseError::Repository(RepositoryError::Conflict(_)) => error_response(
                StatusCode::CONFLICT,
                "conflict",
                "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
                None,
            ),
            UseCaseError::Repository(RepositoryError::Unexpected(source)) => {
                tracing::error!(error = %source, "unexpected repository error");
                error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    INTERNAL_MESSAGE,
                    None,
                )
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ApiJson<T>(pub T);

impl<T, S> FromRequest<S> for ApiJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        Json::<T>::from_request(request, state)
            .await
            .map(|Json(value)| Self(value))
            .map_err(|_| bad_request())
    }
}

impl<T: Serialize> IntoResponse for ApiJson<T> {
    fn into_response(self) -> Response {
        Json(self.0).into_response()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ApiQuery<T>(pub T);

impl<T, S> FromRequestParts<S> for ApiQuery<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|_| bad_request())
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ApiPath<T>(pub T);

impl<T, S> FromRequestParts<S> for ApiPath<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Path::<T>::from_request_parts(parts, state)
            .await
            .map(|Path(value)| Self(value))
            .map_err(|_| bad_request())
    }
}

fn missing_caller() -> Response {
    tracing::error!("request reached a handler without a caller");
    error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        INTERNAL_MESSAGE,
        None,
    )
}

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Caller>()
            .cloned()
            .ok_or_else(missing_caller)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Actor {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if let Some(actor) = parts.extensions.get::<Actor>() {
            return Ok(actor.clone());
        }
        match parts.extensions.get::<Caller>().map(Caller::kind) {
            None => Err(missing_caller()),
            Some(CallerKind::Anonymous) => Err(UseCaseError::Unauthenticated.into_response()),
            Some(_) => Err(error_response(
                StatusCode::BAD_REQUEST,
                "company_required",
                "Selecione uma empresa.",
                None,
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveCompanyKind(pub CompanyKind);

impl<S: Send + Sync> FromRequestParts<S> for ActiveCompanyKind {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<ActiveCompanyKind>()
            .copied()
            .ok_or_else(missing_caller)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};

    use axum::body::{Body, to_bytes};
    use axum::http::header::CONTENT_TYPE;
    use serde::Deserialize;
    use serde_json::{Value, json};
    use uuid::Uuid;

    use super::*;

    async fn read(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn error_of(error: UseCaseError) -> (StatusCode, Value) {
        read(error.into_response()).await
    }

    fn body(code: &str, message: &str) -> Value {
        json!({ "error": { "code": code, "message": message } })
    }

    #[tokio::test]
    async fn invalid_answers_422_with_field() {
        let (status, json) = error_of(DomainError::invalid("name", "Informe o nome.").into()).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            json,
            json!({ "error": { "code": "invalid", "message": "Informe o nome.", "field": "name" } })
        );
    }

    #[tokio::test]
    async fn rule_answers_422_with_its_code() {
        let (status, json) =
            error_of(DomainError::rule("insufficient_stock", "Saldo insuficiente.").into()).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(json, body("insufficient_stock", "Saldo insuficiente."));
    }

    #[tokio::test]
    async fn unauthenticated_answers_401() {
        let (status, json) = error_of(UseCaseError::Unauthenticated).await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(json, body("unauthenticated", "Faça login para continuar."));
    }

    #[tokio::test]
    async fn forbidden_answers_403_without_the_permission() {
        let (status, json) = error_of(UseCaseError::Forbidden("partner:create")).await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(
            json,
            body("forbidden", "Você não tem permissão para esta ação.")
        );
    }

    #[tokio::test]
    async fn not_found_answers_404() {
        let (status, json) = error_of(UseCaseError::NotFound("partner")).await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(json, body("not_found", "Registro não encontrado."));
    }

    #[tokio::test]
    async fn use_case_conflict_answers_409_with_its_code() {
        let (status, json) = error_of(UseCaseError::Conflict {
            code: "ticket_changed",
            message: "Ticket reenviado com outros dados.".into(),
        })
        .await;

        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(
            json,
            body("ticket_changed", "Ticket reenviado com outros dados.")
        );
    }

    #[tokio::test]
    async fn gateway_answers_502_without_details() {
        let (status, json) = error_of(UseCaseError::Gateway {
            service: "smtp",
            source: "connection refused at 10.0.0.1".into(),
        })
        .await;

        assert_eq!(status, StatusCode::BAD_GATEWAY);
        assert_eq!(
            json,
            body(
                "gateway_error",
                "Serviço externo indisponível. Tente novamente em instantes."
            )
        );
    }

    #[tokio::test]
    async fn repository_conflict_answers_409() {
        let (status, json) =
            error_of(RepositoryError::Conflict("users_email_key".into()).into()).await;

        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(
            json,
            body(
                "conflict",
                "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente."
            )
        );
    }

    #[tokio::test]
    async fn unexpected_answers_500_without_details() {
        let (status, json) = error_of(
            RepositoryError::Unexpected("relation party.users does not exist".into()).into(),
        )
        .await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(json, body("internal", "Erro interno. Tente novamente."));
    }

    #[derive(Debug, Deserialize, PartialEq)]
    struct Input {
        name: String,
    }

    fn json_request(body: &str) -> Request {
        Request::builder()
            .method("POST")
            .uri("/")
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    #[tokio::test]
    async fn api_json_reads_the_body() {
        let result = ApiJson::<Input>::from_request(json_request(r#"{"name":"Ana"}"#), &()).await;

        assert_eq!(
            result.ok().map(|ApiJson(input)| input.name),
            Some("Ana".into())
        );
    }

    #[tokio::test]
    async fn api_json_rejects_malformed_body_with_400() {
        let rejection = ApiJson::<Input>::from_request(json_request("{"), &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json, body("bad_request", "Requisição inválida."));
    }

    #[tokio::test]
    async fn api_json_rejects_missing_content_type_with_400() {
        let request = Request::builder()
            .method("POST")
            .uri("/")
            .body(Body::from(r#"{"name":"Ana"}"#))
            .unwrap();

        let rejection = ApiJson::<Input>::from_request(request, &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json, body("bad_request", "Requisição inválida."));
    }

    #[tokio::test]
    async fn api_json_serializes_as_a_response() {
        let (status, json) = read(ApiJson(json!({ "data": 1 })).into_response()).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json, json!({ "data": 1 }));
    }

    #[derive(Debug, Deserialize)]
    struct Paging {
        page: u32,
    }

    fn parts(uri: &str) -> Parts {
        Request::builder()
            .uri(uri)
            .body(Body::empty())
            .unwrap()
            .into_parts()
            .0
    }

    #[tokio::test]
    async fn api_query_reads_the_query_string() {
        let mut parts = parts("/partners?page=2");

        let result = ApiQuery::<Paging>::from_request_parts(&mut parts, &()).await;

        assert_eq!(result.ok().map(|ApiQuery(paging)| paging.page), Some(2));
    }

    #[tokio::test]
    async fn api_query_rejects_invalid_values_with_400() {
        let mut parts = parts("/partners?page=abc");

        let rejection = ApiQuery::<Paging>::from_request_parts(&mut parts, &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json, body("bad_request", "Requisição inválida."));
    }

    #[tokio::test]
    async fn api_path_rejects_a_request_without_route_params_with_400() {
        let mut parts = parts("/partners/1");

        let rejection = ApiPath::<HashMap<String, Uuid>>::from_request_parts(&mut parts, &())
            .await
            .err()
            .unwrap();

        let (status, _) = read(rejection).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn caller_extractor_reads_the_extension() {
        let caller = Caller::new(Some(Uuid::now_v7()), CallerKind::User(Uuid::now_v7()));
        let mut parts = parts("/");
        parts.extensions.insert(caller.clone());

        let result = Caller::from_request_parts(&mut parts, &()).await;

        assert_eq!(result.ok(), Some(caller));
    }

    #[tokio::test]
    async fn caller_extractor_without_extension_answers_500() {
        let mut parts = parts("/");

        let rejection = Caller::from_request_parts(&mut parts, &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(json, body("internal", "Erro interno. Tente novamente."));
    }

    #[tokio::test]
    async fn actor_extractor_reads_the_extension() {
        let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());
        let mut parts = parts("/");
        parts.extensions.insert(actor.caller().clone());
        parts.extensions.insert(actor.clone());

        let result = Actor::from_request_parts(&mut parts, &()).await;

        assert_eq!(result.ok(), Some(actor));
    }

    #[tokio::test]
    async fn actor_extractor_answers_401_for_anonymous_caller() {
        let mut parts = parts("/");
        parts
            .extensions
            .insert(Caller::new(None, CallerKind::Anonymous));

        let rejection = Actor::from_request_parts(&mut parts, &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(json, body("unauthenticated", "Faça login para continuar."));
    }

    #[tokio::test]
    async fn actor_extractor_answers_400_company_required_for_user_without_company() {
        let mut parts = parts("/");
        parts
            .extensions
            .insert(Caller::new(None, CallerKind::User(Uuid::now_v7())));

        let rejection = Actor::from_request_parts(&mut parts, &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json, body("company_required", "Selecione uma empresa."));
    }

    #[test]
    fn error_body_and_page_meta_have_schemas() {
        use utoipa::PartialSchema;

        let error = serde_json::to_value(ErrorBody::schema()).unwrap();
        let meta = serde_json::to_value(crate::pagination::PageMeta::schema()).unwrap();

        assert!(error.to_string().contains("ErrorDetail"));
        assert!(meta.to_string().contains("per_page"));
    }

    #[tokio::test]
    async fn actor_extractor_answers_400_company_required_for_integration_without_company() {
        let mut parts = parts("/");
        parts
            .extensions
            .insert(Caller::new(None, CallerKind::Integration(Uuid::now_v7())));

        let rejection = Actor::from_request_parts(&mut parts, &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json, body("company_required", "Selecione uma empresa."));
    }

    #[tokio::test]
    async fn actor_extractor_without_caller_answers_500() {
        let mut parts = parts("/");

        let rejection = Actor::from_request_parts(&mut parts, &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(json, body("internal", "Erro interno. Tente novamente."));
    }

    #[tokio::test]
    async fn api_json_rejects_a_body_of_the_wrong_shape_with_400() {
        let rejection = ApiJson::<Input>::from_request(json_request(r#"{"name":1}"#), &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json, body("bad_request", "Requisição inválida."));
    }

    #[tokio::test]
    async fn api_query_rejects_a_missing_required_value_with_400() {
        let mut parts = parts("/partners");

        let rejection = ApiQuery::<Paging>::from_request_parts(&mut parts, &())
            .await
            .err()
            .unwrap();

        let (status, json) = read(rejection).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json, body("bad_request", "Requisição inválida."));
    }

    #[tokio::test]
    async fn errors_answer_json() {
        let response = UseCaseError::NotFound("partner").into_response();

        assert_eq!(
            response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("application/json")
        );
    }

    #[test]
    fn error_body_schema_has_code_message_and_optional_field() {
        use utoipa::PartialSchema;

        let schema = serde_json::to_value(ErrorDetail::schema()).unwrap();

        assert_eq!(schema["required"], json!(["code", "message"]));
        assert!(schema["properties"].get("field").is_some());
    }
}
