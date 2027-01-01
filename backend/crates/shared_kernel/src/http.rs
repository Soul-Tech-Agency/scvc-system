use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2_v0_10::{Digest, Sha256};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::actor::{Actor, Caller, CallerKind};
use crate::error::{
    Detailed, DetailedStatus, DomainError, PathMessage, RepositoryError, StockShortfall,
    UseCaseError, root_cause,
};
use crate::idempotency::RequestKey;

const BAD_REQUEST_MESSAGE: &str = "Requisição inválida.";
const COMPANY_REQUIRED_MESSAGE: &str = "Selecione uma companhia.";
const UNAUTHENTICATED_MESSAGE: &str = "Faça login para continuar.";
const FORBIDDEN_MESSAGE: &str = "Você não tem permissão para esta ação.";
const NOT_FOUND_MESSAGE: &str = "Registro não encontrado.";
const GATEWAY_MESSAGE: &str = "Serviço externo indisponível. Tente novamente em instantes.";
const CONFLICT_MESSAGE: &str =
    "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.";
const INTERNAL_MESSAGE: &str = "Erro interno. Tente novamente.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<ErrorBalance>,
    /// ADR 0032 D5: the closed harvest of `harvest_closing_in_force`; omitted
    /// otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harvest_id: Option<uuid::Uuid>,
    /// ADR 0035 D12: every refused item of `invalid`; omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<PathMessage>,
    /// ADR 0035 D7: the value paths of `form_overflow`, `null` the page itself; omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Option<String>>,
    /// ADR 0035 D4: the first block that doesn't fit of `template_overflow`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
    /// ADR 0035 D4: how far `template_overflow` passes the page, in millimeters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excess_mm: Option<String>,
    /// ADR 0035 Amendment 1: the active template holding the name of `template_name_in_use`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflicting_template_id: Option<uuid::Uuid>,
    /// ADR 0035 A2.11: the pages `document_too_long` would have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_count: Option<u32>,
    /// The titles found by `possible_duplicate_title`; omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub duplicates: Vec<ErrorDuplicateTitle>,
    /// What `possible_duplicate_title` found for a purchase opened from a note; omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registered: Vec<ErrorRegistered>,
    /// ADR 0045 D9: what a `period_closed` refusal is about; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<PeriodScope>,
    /// ADR 0045 D9: the closed month (`yyyy-MM`) of `period_closed`; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(example = "2026-10")]
    pub month: Option<String>,
    /// ADR 0045 D9: the account of a `period_closed` with scope `account`; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<uuid::Uuid>,
    /// ADR 0045 D9: the required accounts still open of `month_accounts_open`; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_accounts: Option<Vec<ErrorOpenAccount>>,
    /// ADR 0045 D9: the number of differences of `period_not_reconciled`; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub differences: Option<i64>,
    /// ADR 0045 D9: the balance difference of `period_not_reconciled`, in cents; omitted
    /// otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difference_cents: Option<i64>,
    /// ADR 0037: the title that blocks `title_has_settlements` and `sale_split_locked`; omitted
    /// otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_id: Option<uuid::Uuid>,
    /// ADR 0041 §6c: the contract of the refused part of a sale; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_id: Option<uuid::Uuid>,
    /// The purchase that holds the note of `invoice_has_purchase`; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchase_id: Option<uuid::Uuid>,
    /// The purchase of supplies that holds the note of `invoice_has_purchase`; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_purchase_id: Option<uuid::Uuid>,
    /// The scale ticket of `invoice_has_ticket`, for who may read it; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket_id: Option<uuid::Uuid>,
    /// ADR 0041 §6c: the contracts taken past their quantity by `allocation_over_contract`;
    /// omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub over_contract: Vec<ErrorOverContract>,
}

pub use crate::error::{
    ErrorDuplicateTitle, ErrorOpenAccount, ErrorOverContract, ErrorRegistered, PeriodScope,
};

/// The product's unit of an `ErrorBalance`, as `ProductData.unit` (schema only).
#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
#[allow(dead_code)]
pub enum ErrorBalanceUnit {
    Kilogram,
    Liter,
    Unit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ErrorBalance {
    /// The movement's position in a batch; 0 on `POST /movements`.
    #[schema(example = 0, minimum = 0)]
    pub index: usize,
    /// The line: 0 the origin, 1 the destination.
    #[schema(example = 0, minimum = 0, maximum = 1)]
    pub line: usize,
    pub product_id: uuid::Uuid,
    /// `null`: the company's own stock.
    #[schema(required = true)]
    pub owner_id: Option<uuid::Uuid>,
    /// `null`: sem safra.
    #[schema(required = true)]
    pub harvest_id: Option<uuid::Uuid>,
    #[schema(value_type = ErrorBalanceUnit, example = "kilogram")]
    pub unit: String,
    /// The balance before the line, in the product's smallest unit; `null` without
    /// `stock_balance:read`.
    #[schema(required = true, example = -97418530)]
    pub current: Option<i64>,
    /// `current` plus the line's quantity; `null` without `stock_balance:read`.
    #[schema(required = true, example = -145734150)]
    pub resulting: Option<i64>,
}

impl ErrorBalance {
    pub fn of(shortfall: StockShortfall, shows_balances: bool) -> Self {
        Self {
            index: shortfall.index,
            line: shortfall.line,
            product_id: shortfall.product_id,
            owner_id: shortfall.owner_id,
            harvest_id: shortfall.harvest_id,
            unit: shortfall.unit,
            current: shows_balances.then_some(shortfall.current),
            resulting: shows_balances.then_some(shortfall.resulting),
        }
    }
}

impl ErrorBody {
    pub fn new(code: &str, message: &str) -> Self {
        Self {
            error: ErrorDetail {
                code: code.to_string(),
                message: message.to_string(),
                ..ErrorDetail::default()
            },
        }
    }

    pub fn with_field(mut self, field: &str) -> Self {
        self.error.field = Some(field.to_string());
        self
    }

    pub fn with_reason(mut self, reason: &str) -> Self {
        self.error.reason = Some(reason.to_string());
        self
    }
}

pub fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(ErrorBody::new(code, message))).into_response()
}

impl IntoResponse for UseCaseError {
    fn into_response(self) -> Response {
        let (status, body) = self.parts();
        (status, Json(body)).into_response()
    }
}

fn body(code: &str, message: &str) -> ErrorBody {
    ErrorBody::new(code, message)
}

impl UseCaseError {
    fn parts(self) -> (StatusCode, ErrorBody) {
        match self {
            UseCaseError::Domain(DomainError::Invalid { field, message }) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                body("invalid", &message).with_field(field),
            ),
            UseCaseError::Domain(DomainError::Rule { code, message }) => {
                (StatusCode::UNPROCESSABLE_ENTITY, body(code, &message))
            }
            UseCaseError::FieldRule {
                code,
                field,
                message,
            } => (
                StatusCode::UNPROCESSABLE_ENTITY,
                body(code, &message).with_field(field),
            ),
            UseCaseError::StockShortfall {
                code,
                message,
                field,
                shortfall,
                shows_balances,
            } => {
                let mut body = body(code, &message).with_field(field);
                body.error.balance = Some(ErrorBalance::of(*shortfall, shows_balances));
                (StatusCode::UNPROCESSABLE_ENTITY, body)
            }
            UseCaseError::Refused {
                code,
                message,
                reason,
                harvest_id,
            } => {
                let mut body = body(code, &message);
                body.error.reason = reason.map(str::to_string);
                body.error.harvest_id = harvest_id;
                (StatusCode::UNPROCESSABLE_ENTITY, body)
            }
            UseCaseError::Detailed(detailed) => detailed_parts(*detailed),
            UseCaseError::PeriodClosed {
                message,
                scope,
                month,
                account_id,
            }
            | UseCaseError::Repository(RepositoryError::PeriodClosed {
                message,
                scope,
                month,
                account_id,
            }) => {
                let mut body = body("period_closed", &message);
                body.error.scope = Some(scope);
                body.error.month = Some(month.format("%Y-%m").to_string());
                body.error.account_id = account_id.filter(|_| scope == PeriodScope::Account);
                (StatusCode::UNPROCESSABLE_ENTITY, body)
            }
            UseCaseError::CloseRefused {
                code,
                message,
                month,
                differences,
                difference_cents,
                open_accounts,
            } => {
                let mut body = body(code, &message);
                body.error.month = month.map(|month| month.format("%Y-%m").to_string());
                body.error.differences = differences.map(i64::from);
                body.error.difference_cents = difference_cents;
                body.error.open_accounts = open_accounts.map(|accounts| *accounts);
                (StatusCode::UNPROCESSABLE_ENTITY, body)
            }
            UseCaseError::AtIndex { index, error } => {
                let (status, mut body) = error.parts();
                body.error.index = Some(index);
                (status, body)
            }
            UseCaseError::Unauthenticated => (
                StatusCode::UNAUTHORIZED,
                body("unauthenticated", UNAUTHENTICATED_MESSAGE),
            ),
            UseCaseError::Forbidden(_) => {
                (StatusCode::FORBIDDEN, body("forbidden", FORBIDDEN_MESSAGE))
            }
            UseCaseError::ForbiddenBecause { message, .. } => {
                (StatusCode::FORBIDDEN, body("forbidden", &message))
            }
            UseCaseError::NotFound(_) => {
                (StatusCode::NOT_FOUND, body("not_found", NOT_FOUND_MESSAGE))
            }
            UseCaseError::Conflict { code, message } => {
                (StatusCode::CONFLICT, body(code, &message))
            }
            UseCaseError::RateLimited { code, message } => {
                (StatusCode::TOO_MANY_REQUESTS, body(code, &message))
            }
            UseCaseError::Gateway { service, source } => {
                tracing::error!(service, error = %source, "external service failed");
                (
                    StatusCode::BAD_GATEWAY,
                    body("gateway_error", GATEWAY_MESSAGE),
                )
            }
            UseCaseError::Repository(RepositoryError::Conflict(_)) => {
                (StatusCode::CONFLICT, body("conflict", CONFLICT_MESSAGE))
            }
            UseCaseError::Repository(RepositoryError::Unexpected(source)) => {
                tracing::error!(error = %root_cause(&*source), "unexpected repository error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    body("internal", INTERNAL_MESSAGE),
                )
            }
        }
    }
}

fn detailed_parts(detailed: Detailed) -> (StatusCode, ErrorBody) {
    let Detailed {
        status,
        code,
        message,
        field,
        details,
        fields,
        block,
        excess_mm,
        conflicting_template_id,
        page_count,
        duplicates,
        registered,
        title_id,
        contract_id,
        purchase_id,
        input_purchase_id,
        ticket_id,
        over_contract,
    } = detailed;
    let status = match status {
        DetailedStatus::NotFound => StatusCode::NOT_FOUND,
        DetailedStatus::Conflict => StatusCode::CONFLICT,
        DetailedStatus::Gone => StatusCode::GONE,
        DetailedStatus::UnprocessableEntity => StatusCode::UNPROCESSABLE_ENTITY,
        DetailedStatus::ServiceUnavailable => StatusCode::SERVICE_UNAVAILABLE,
    };
    let body = ErrorBody {
        error: ErrorDetail {
            code: code.to_string(),
            message,
            field,
            details,
            fields,
            block,
            excess_mm,
            conflicting_template_id,
            page_count,
            duplicates,
            registered,
            title_id,
            contract_id,
            purchase_id,
            input_purchase_id,
            ticket_id,
            over_contract,
            ..ErrorDetail::default()
        },
    };
    (status, body)
}

fn internal_error_response() -> Response {
    error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        INTERNAL_MESSAGE,
    )
}

fn bad_request() -> Response {
    error_response(StatusCode::BAD_REQUEST, "bad_request", BAD_REQUEST_MESSAGE)
}

fn missing_caller() -> Response {
    tracing::error!("the request has no caller: the route is outside the caller middleware");
    internal_error_response()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanyRejection {
    MalformedHeader,
    NotAMember,
}

#[derive(Debug, Clone, Default)]
pub struct ActorUse(Arc<AtomicBool>);

impl ActorUse {
    pub fn is_used(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn mark(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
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

impl<S, T> axum::extract::OptionalFromRequest<S> for ApiJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Option<Self>, Self::Rejection> {
        let (parts, body) = request.into_parts();
        let bytes = Bytes::from_request(Request::from_parts(parts.clone(), body), state)
            .await
            .map_err(|_| bad_request())?;
        if bytes.is_empty() {
            return Ok(None);
        }
        <Self as FromRequest<S>>::from_request(Request::from_parts(parts, Body::from(bytes)), state)
            .await
            .map(Some)
    }
}

/// `ApiJson` plus the optional `Idempotency-Key` header, a UUID.
#[derive(Debug, Clone)]
pub struct IdempotentJson<T>(pub T, pub Option<RequestKey>);

impl<S, T> FromRequest<S> for IdempotentJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Some(key) = idempotency_key(request.headers()).map_err(|()| bad_request())? else {
            let ApiJson(value) =
                <ApiJson<T> as FromRequest<S>>::from_request(request, state).await?;
            return Ok(Self(value, None));
        };
        let (parts, body) = request.into_parts();
        let bytes = Bytes::from_request(Request::from_parts(parts.clone(), body), state)
            .await
            .map_err(|_| bad_request())?;
        let request_hash = request_hash(&parts, &bytes).map_err(|_| bad_request())?;
        let ApiJson(value) = <ApiJson<T> as FromRequest<S>>::from_request(
            Request::from_parts(parts, Body::from(bytes)),
            state,
        )
        .await?;
        Ok(Self(value, Some(RequestKey { key, request_hash })))
    }
}

/// The optional `Idempotency-Key` header, a UUID, of a route whose body may differ between the
/// retries of one request: the body isn't part of the hash.
#[derive(Debug, Clone)]
pub struct IdempotentRequest(pub Option<RequestKey>);

impl<S> FromRequestParts<S> for IdempotentRequest
where
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let Some(key) = idempotency_key(&parts.headers).map_err(|()| bad_request())? else {
            return Ok(Self(None));
        };
        let request_hash = request_hash(parts, b"null").map_err(|_| bad_request())?;
        Ok(Self(Some(RequestKey { key, request_hash })))
    }
}

fn idempotency_key(headers: &HeaderMap) -> Result<Option<Uuid>, ()> {
    let mut headers = headers.get_all("idempotency-key").iter();
    let Some(header) = headers.next() else {
        return Ok(None);
    };
    if headers.next().is_some() {
        return Err(());
    }
    header
        .to_str()
        .ok()
        .and_then(|header| Uuid::try_parse(header).ok())
        .map(Some)
        .ok_or(())
}

fn request_hash(parts: &Parts, body: &[u8]) -> serde_json::Result<String> {
    let mut json: serde_json::Value = serde_json::from_slice(body)?;
    json.sort_all_objects();
    let request = format!("{}\n{}\n{json}", parts.method, parts.uri.path());
    Ok(format!("{:x}", Sha256::digest(request)))
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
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

impl<S, T> FromRequestParts<S> for ApiPath<T>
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

impl<S> FromRequestParts<S> for Caller
where
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Caller>()
            .cloned()
            .ok_or_else(missing_caller)
    }
}

impl<S> FromRequestParts<S> for Actor
where
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if let Some(actor) = parts.extensions.get::<Actor>() {
            if let Some(actor_use) = parts.extensions.get::<ActorUse>() {
                actor_use.mark();
            }
            return Ok(actor.clone());
        }
        match parts.extensions.get::<CompanyRejection>() {
            Some(CompanyRejection::MalformedHeader) => return Err(bad_request()),
            Some(CompanyRejection::NotAMember) => {
                return Err(UseCaseError::Forbidden("member").into_response());
            }
            None => {}
        }

        match parts.extensions.get::<Caller>().map(Caller::kind) {
            Some(CallerKind::Anonymous) => Err(UseCaseError::Unauthenticated.into_response()),
            Some(_) => Err(error_response(
                StatusCode::BAD_REQUEST,
                "company_required",
                COMPANY_REQUIRED_MESSAGE,
            )),
            None => Err(missing_caller()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::Request as HttpRequest;
    use axum::routing::{get, post};
    use serde_json::{Value, json};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;

    async fn body_of(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn assert_error(error: UseCaseError, status: StatusCode, expected: Value) {
        let response = error.into_response();

        assert_eq!(response.status(), status);
        assert_eq!(body_of(response).await, expected);
    }

    #[tokio::test]
    async fn a_stock_shortfall_names_the_balance_and_shows_the_quantities_only_when_allowed() {
        let product = uuid::Uuid::now_v7();
        let owner = uuid::Uuid::now_v7();
        let shortfall = StockShortfall {
            index: 0,
            line: 0,
            product_id: product,
            owner_id: Some(owner),
            harvest_id: None,
            unit: "kilogram".to_string(),
            current: -10,
            resulting: -25,
        };
        for (shows, current, resulting) in [
            (true, json!(-10), json!(-25)),
            (false, Value::Null, Value::Null),
        ] {
            assert_error(
                UseCaseError::StockShortfall {
                    code: "negative_balance_unconfirmed",
                    message: "Fica negativo.".to_string(),
                    field: "lines.0.quantity",
                    shortfall: Box::new(shortfall.clone()),
                    shows_balances: shows,
                },
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({ "error": {
                    "code": "negative_balance_unconfirmed", "message": "Fica negativo.",
                    "field": "lines.0.quantity",
                    "balance": {
                        "index": 0, "line": 0, "product_id": product, "owner_id": owner,
                        "harvest_id": null, "unit": "kilogram",
                        "current": current, "resulting": resulting,
                    },
                } }),
            )
            .await;
        }
    }

    #[test]
    fn a_reason_is_written_only_when_set_so_every_other_body_stays_the_same() {
        let plain =
            ErrorBody::new("signature_not_verified", "A assinatura não confere.").with_field("xml");
        let with_reason = plain.clone().with_reason("digest_mismatch");

        assert_eq!(
            serde_json::to_string(&plain).unwrap(),
            r#"{"error":{"code":"signature_not_verified","message":"A assinatura não confere.","field":"xml"}}"#
        );
        assert_eq!(
            serde_json::to_value(&with_reason).unwrap(),
            json!({ "error": { "code": "signature_not_verified", "message": "A assinatura não confere.", "field": "xml", "reason": "digest_mismatch" } })
        );
        assert_eq!(
            serde_json::from_value::<ErrorBody>(
                json!({ "error": { "code": "x", "message": "y" } })
            )
            .unwrap()
            .error
            .reason,
            None
        );
    }

    #[tokio::test]
    async fn invalid_answers_422_with_its_field() {
        assert_error(
            DomainError::Invalid {
                field: "document",
                message: "CPF inválido.".to_string(),
            }
            .into(),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "invalid", "message": "CPF inválido.", "field": "document" } }),
        )
        .await;
    }

    #[tokio::test]
    async fn rule_answers_422_with_its_code_and_no_field() {
        assert_error(
            DomainError::Rule {
                code: "insufficient_stock",
                message: "Saldo insuficiente.".to_string(),
            }
            .into(),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "insufficient_stock", "message": "Saldo insuficiente." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_refusal_answers_422_with_its_reason_and_harvest_only_when_set() {
        let harvest_id = uuid::Uuid::now_v7();
        assert_error(
            UseCaseError::Refused {
                code: "harvest_closing_in_force",
                message: "A safra Soja 2026/27 está fechada.".to_string(),
                reason: None,
                harvest_id: Some(harvest_id),
            },
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "harvest_closing_in_force", "message": "A safra Soja 2026/27 está fechada.", "harvest_id": harvest_id } }),
        )
        .await;
        assert_error(
            UseCaseError::Refused {
                code: "movement_not_reversible",
                message: "Este movimento já foi estornado.".to_string(),
                reason: Some("already_reversed"),
                harvest_id: None,
            },
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "movement_not_reversible", "message": "Este movimento já foi estornado.", "reason": "already_reversed" } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_detailed_error_answers_its_status_with_only_the_fields_it_sets() {
        assert_error(
            Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "document_too_long",
                "O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos.",
            )
            .with_page_count(12)
            .into(),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "document_too_long", "message": "O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos.", "page_count": 12 } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_detailed_refusal_carries_its_title_its_contract_and_the_contracts_it_passes() {
        let id = Uuid::now_v7();
        assert_error(
            Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "allocation_over_contract",
                "Mensagem.",
            )
            .with_field("allocations[1].quantity")
            .with_title(id)
            .with_contract(id)
            .with_over_contract(vec![ErrorOverContract {
                contract_id: id,
                number: "015".to_string(),
                excess: 1_500_000,
            }])
            .into(),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": {
                "code": "allocation_over_contract",
                "message": "Mensagem.",
                "field": "allocations[1].quantity",
                "title_id": id,
                "contract_id": id,
                "over_contract": [{ "contract_id": id, "number": "015", "excess": 1_500_000 }]
            } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_purchase_of_supplies_is_named_apart_and_what_looks_the_same_is_listed() {
        let id = Uuid::now_v7();
        assert_error(
            Detailed::new(DetailedStatus::Conflict, "a_code", "Mensagem.")
                .with_input_purchase(id)
                .with_registered(vec![ErrorRegistered {
                    kind: "title".to_string(),
                    id: None,
                    label: None,
                    date: chrono::NaiveDate::from_ymd_opt(2026, 11, 10).unwrap(),
                    amount: Some(3_100_000),
                    reason: Some("same_amount".to_string()),
                }])
                .into(),
            StatusCode::CONFLICT,
            json!({ "error": {
                "code": "a_code",
                "message": "Mensagem.",
                "input_purchase_id": id,
                "registered": [{
                    "kind": "title", "id": null, "label": null, "date": "2026-11-10",
                    "amount": 3_100_000, "reason": "same_amount"
                }]
            } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_note_with_a_ticket_names_it() {
        let id = Uuid::now_v7();
        assert_error(
            Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "invoice_has_ticket",
                "Mensagem.",
            )
            .with_ticket(id)
            .into(),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "invoice_has_ticket", "message": "Mensagem.", "ticket_id": id } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_note_already_used_names_its_purchase() {
        let id = Uuid::now_v7();
        assert_error(
            Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "invoice_has_purchase",
                "Mensagem.",
            )
            .with_purchase(id)
            .into(),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "invoice_has_purchase", "message": "Mensagem.", "purchase_id": id } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_detailed_invalid_carries_the_first_field_and_every_detail_with_its_offset() {
        let detailed = Detailed::new(
            DetailedStatus::UnprocessableEntity,
            "invalid",
            "Corrija os campos marcados.",
        )
        .with_field("free_values.f_produtox")
        .with_details(vec![
            PathMessage::new("free_values.f_produtox", "Preencha Produto."),
            PathMessage::new(
                "body.0.content.1",
                "O texto tem caracteres que não podem ser impressos.",
            )
            .at_offset(3),
        ]);
        assert_error(
            detailed.into(),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": {
                "code": "invalid",
                "message": "Corrija os campos marcados.",
                "field": "free_values.f_produtox",
                "details": [
                    { "path": "free_values.f_produtox", "message": "Preencha Produto." },
                    { "path": "body.0.content.1", "message": "O texto tem caracteres que não podem ser impressos.", "offset": 3 }
                ]
            } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_detailed_overflow_names_its_block_excess_and_value_paths() {
        let mut template = Detailed::new(
            DetailedStatus::UnprocessableEntity,
            "template_overflow",
            "O modelo passa de uma página.",
        );
        template.block = Some("b_tabprodx".to_string());
        template.excess_mm = Some("12.4".to_string());
        assert_error(
            template.into(),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "template_overflow", "message": "O modelo passa de uma página.", "block": "b_tabprodx", "excess_mm": "12.4" } }),
        )
        .await;

        let mut form = Detailed::new(
            DetailedStatus::UnprocessableEntity,
            "form_overflow",
            "O formulário não cabe em uma página.",
        );
        form.fields = vec![Some("values.b_tabprodx.1.f_produtox".to_string()), None];
        assert_error(
            form.into(),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "form_overflow", "message": "O formulário não cabe em uma página.", "fields": ["values.b_tabprodx.1.f_produtox", null] } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_detailed_service_unavailable_answers_503_with_its_code() {
        assert_error(
            Detailed::new(
                DetailedStatus::ServiceUnavailable,
                "render_busy",
                "O sistema está ocupado. Tente de novo em instantes.",
            )
            .into(),
            StatusCode::SERVICE_UNAVAILABLE,
            json!({ "error": { "code": "render_busy", "message": "O sistema está ocupado. Tente de novo em instantes." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_detailed_not_found_and_a_detailed_gone_answer_404_and_410() {
        assert_error(
            Detailed::new(DetailedStatus::NotFound, "not_found", "Envio não encontrado.")
                .with_field("upload_id")
                .into(),
            StatusCode::NOT_FOUND,
            json!({ "error": { "code": "not_found", "message": "Envio não encontrado.", "field": "upload_id" } }),
        )
        .await;
        assert_error(
            Detailed::new(DetailedStatus::Gone, "upload_expired", "O envio expirou.").into(),
            StatusCode::GONE,
            json!({ "error": { "code": "upload_expired", "message": "O envio expirou." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_detailed_conflict_answers_409_with_the_conflicting_template() {
        let holder = Uuid::now_v7();
        let mut detailed = Detailed::new(
            DetailedStatus::Conflict,
            "template_name_in_use",
            "Já existe um modelo com este nome.",
        )
        .with_field("name");
        detailed.conflicting_template_id = Some(holder);
        assert_error(
            detailed.into(),
            StatusCode::CONFLICT,
            json!({ "error": { "code": "template_name_in_use", "message": "Já existe um modelo com este nome.", "field": "name", "conflicting_template_id": holder } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_detailed_error_inside_a_batch_keeps_its_fields_and_adds_the_index() {
        assert_error(
            UseCaseError::from(
                Detailed::new(DetailedStatus::UnprocessableEntity, "invalid", "Inválido.")
                    .with_page_count(11),
            )
            .at_index(2),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "invalid", "message": "Inválido.", "index": 2, "page_count": 11 } }),
        )
        .await;
    }

    #[test]
    fn an_error_body_without_the_detailed_fields_reads_them_as_empty() {
        let body: ErrorBody = serde_json::from_value(
            json!({ "error": { "code": "not_found", "message": "Registro não encontrado." } }),
        )
        .unwrap();

        assert_eq!(
            body,
            ErrorBody::new("not_found", "Registro não encontrado.")
        );
        assert!(body.error.details.is_empty());
        assert!(body.error.fields.is_empty());
    }

    #[tokio::test]
    async fn a_field_rule_answers_422_with_its_code_and_its_field() {
        assert_error(
            UseCaseError::FieldRule {
                code: "account_has_transactions",
                field: "opening_on",
                message: "A data de abertura não pode ficar depois do primeiro lançamento (10/10/2026)."
                    .to_string(),
            },
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "account_has_transactions", "message": "A data de abertura não pode ficar depois do primeiro lançamento (10/10/2026).", "field": "opening_on" } }),
        )
        .await;
    }

    #[tokio::test]
    async fn forbidden_answers_403_with_the_generic_message_unless_one_is_given() {
        assert_error(
            UseCaseError::Forbidden("account:update"),
            StatusCode::FORBIDDEN,
            json!({ "error": { "code": "forbidden", "message": "Você não tem permissão para esta ação." } }),
        )
        .await;
        assert_error(
            UseCaseError::ForbiddenBecause {
                permission: "owner",
                message: "Só o dono pode corrigir o saldo inicial ou a data de abertura de uma conta com lançamentos."
                    .to_string(),
            },
            StatusCode::FORBIDDEN,
            json!({ "error": { "code": "forbidden", "message": "Só o dono pode corrigir o saldo inicial ou a data de abertura de uma conta com lançamentos." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn unauthenticated_answers_401() {
        assert_error(
            UseCaseError::Unauthenticated,
            StatusCode::UNAUTHORIZED,
            json!({ "error": { "code": "unauthenticated", "message": "Faça login para continuar." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn forbidden_answers_403_without_naming_the_permission() {
        assert_error(
            UseCaseError::Forbidden("partner:create"),
            StatusCode::FORBIDDEN,
            json!({ "error": { "code": "forbidden", "message": "Você não tem permissão para esta ação." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn not_found_answers_404() {
        assert_error(
            UseCaseError::NotFound("partner"),
            StatusCode::NOT_FOUND,
            json!({ "error": { "code": "not_found", "message": "Registro não encontrado." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn usecase_conflict_answers_409_with_its_code() {
        assert_error(
            UseCaseError::Conflict {
                code: "ticket_changed",
                message: "O ticket foi reenviado com outros dados.".to_string(),
            },
            StatusCode::CONFLICT,
            json!({ "error": { "code": "ticket_changed", "message": "O ticket foi reenviado com outros dados." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn rate_limited_answers_429_with_its_code() {
        assert_error(
            UseCaseError::RateLimited {
                code: "too_many_attempts",
                message: "Muitas tentativas. Tente de novo mais tarde.".to_string(),
            },
            StatusCode::TOO_MANY_REQUESTS,
            json!({ "error": { "code": "too_many_attempts", "message": "Muitas tentativas. Tente de novo mais tarde." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn gateway_answers_502_without_details() {
        assert_error(
            UseCaseError::Gateway {
                service: "smtp",
                source: "connection refused by 10.0.0.1".into(),
            },
            StatusCode::BAD_GATEWAY,
            json!({ "error": { "code": "gateway_error", "message": "Serviço externo indisponível. Tente novamente em instantes." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn repository_conflict_answers_409() {
        assert_error(
            RepositoryError::Conflict("users_email_key".to_string()).into(),
            StatusCode::CONFLICT,
            json!({ "error": { "code": "conflict", "message": "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente." } }),
        )
        .await;
    }

    #[tokio::test]
    async fn unexpected_answers_500_without_details() {
        assert_error(
            RepositoryError::Unexpected("relation party.users does not exist".into()).into(),
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "error": { "code": "internal", "message": "Erro interno. Tente novamente." } }),
        )
        .await;
    }

    fn period_closed(scope: PeriodScope, account_id: Option<uuid::Uuid>) -> UseCaseError {
        UseCaseError::PeriodClosed {
            message: "Período fechado.".to_string(),
            scope,
            month: chrono::NaiveDate::from_ymd_opt(2026, 9, 30).unwrap(),
            account_id,
        }
    }

    #[tokio::test]
    async fn an_account_period_closed_answers_422_with_its_scope_month_and_account() {
        let account_id = uuid::Uuid::now_v7();
        assert_error(
            period_closed(PeriodScope::Account, Some(account_id)),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": {
                "code": "period_closed",
                "message": "Período fechado.",
                "scope": "account",
                "month": "2026-09",
                "account_id": account_id,
            } }),
        )
        .await;
    }

    #[tokio::test]
    async fn an_intercompany_period_closed_never_carries_an_account() {
        assert_error(
            period_closed(PeriodScope::Intercompany, Some(uuid::Uuid::now_v7())),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": {
                "code": "period_closed",
                "message": "Período fechado.",
                "scope": "intercompany",
                "month": "2026-09",
            } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_month_period_closed_carries_the_month_only() {
        assert_error(
            period_closed(PeriodScope::Month, None),
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": {
                "code": "period_closed",
                "message": "Período fechado.",
                "scope": "month",
                "month": "2026-09",
            } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_close_refusal_answers_422_with_its_differences() {
        assert_error(
            UseCaseError::CloseRefused {
                code: "period_not_reconciled",
                message: "Ainda há 3 diferenças.".to_string(),
                month: None,
                differences: Some(3),
                difference_cents: Some(-500),
                open_accounts: None,
            },
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": {
                "code": "period_not_reconciled",
                "message": "Ainda há 3 diferenças.",
                "differences": 3,
                "difference_cents": -500,
            } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_close_refusal_with_a_month_carries_it_as_year_and_month() {
        assert_error(
            UseCaseError::CloseRefused {
                code: "period_close_order",
                message: "Feche 10/2026 desta conta antes.".to_string(),
                month: chrono::NaiveDate::from_ymd_opt(2026, 10, 1),
                differences: None,
                difference_cents: None,
                open_accounts: None,
            },
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": {
                "code": "period_close_order",
                "message": "Feche 10/2026 desta conta antes.",
                "month": "2026-10",
            } }),
        )
        .await;
    }

    #[tokio::test]
    async fn a_month_close_refusal_names_the_open_accounts() {
        let account_id = uuid::Uuid::now_v7();
        assert_error(
            UseCaseError::CloseRefused {
                code: "month_accounts_open",
                message: "Ainda há contas abertas neste mês: Caixa.".to_string(),
                month: None,
                differences: None,
                difference_cents: None,
                open_accounts: Some(Box::new(vec![ErrorOpenAccount {
                    id: account_id,
                    name: "Caixa".to_string(),
                }])),
            },
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": {
                "code": "month_accounts_open",
                "message": "Ainda há contas abertas neste mês: Caixa.",
                "open_accounts": [{ "id": account_id, "name": "Caixa" }],
            } }),
        )
        .await;
    }

    #[derive(Deserialize, Serialize)]
    struct Input {
        name: String,
    }

    #[derive(Deserialize)]
    struct Filters {
        page: u32,
    }

    async fn echo_json(ApiJson(input): ApiJson<Input>) -> Json<Input> {
        Json(input)
    }

    async fn echo_optional_json(input: Option<ApiJson<Input>>) -> String {
        input.map_or_else(|| "none".to_string(), |ApiJson(input)| input.name)
    }

    async fn echo_idempotent_json(
        IdempotentJson(input, request): IdempotentJson<Value>,
    ) -> Json<Value> {
        Json(json!({
            "input": input,
            "key": request.as_ref().map(|request| request.key),
            "hash": request.map(|request| request.request_hash),
        }))
    }

    async fn echo_idempotent_input(IdempotentJson(input, _): IdempotentJson<Input>) -> Json<Input> {
        Json(input)
    }

    async fn echo_query(ApiQuery(filters): ApiQuery<Filters>) -> String {
        filters.page.to_string()
    }

    async fn echo_path(ApiPath(id): ApiPath<Uuid>) -> String {
        id.to_string()
    }

    async fn caller_kind(caller: Caller) -> String {
        format!("{:?}", caller.kind())
    }

    async fn actor_company(actor: Actor) -> String {
        actor.company_id().to_string()
    }

    fn router() -> Router {
        Router::new()
            .route("/json", post(echo_json))
            .route("/optional-json", post(echo_optional_json))
            .route(
                "/idempotent-json",
                post(echo_idempotent_json).put(echo_idempotent_json),
            )
            .route("/other-idempotent-json", post(echo_idempotent_json))
            .route(
                "/idempotent-input",
                post(echo_idempotent_input).layer(axum::extract::DefaultBodyLimit::max(64)),
            )
            .route("/query", get(echo_query))
            .route("/path/{id}", get(echo_path))
            .route("/caller", get(caller_kind))
            .route("/actor", get(actor_company))
    }

    async fn send(request: HttpRequest<Body>) -> Response {
        router().oneshot(request).await.unwrap()
    }

    fn bad_request_body() -> Value {
        json!({ "error": { "code": "bad_request", "message": "Requisição inválida." } })
    }

    #[tokio::test]
    async fn api_json_reads_a_valid_body() {
        let response = send(
            HttpRequest::post("/json")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Maria"}"#))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_of(response).await, json!({ "name": "Maria" }));
    }

    #[tokio::test]
    async fn api_json_rejects_malformed_json_with_bad_request() {
        let response = send(
            HttpRequest::post("/json")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"#))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn api_json_rejects_a_missing_content_type_with_bad_request() {
        let response = send(
            HttpRequest::post("/json")
                .body(Body::from(r#"{"name":"Maria"}"#))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn api_json_rejects_a_body_with_a_missing_field_with_bad_request() {
        let response = send(
            HttpRequest::post("/json")
                .header("content-type", "application/json")
                .body(Body::from(r#"{}"#))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn api_json_rejects_a_field_of_the_wrong_type_with_bad_request() {
        let response = send(
            HttpRequest::post("/json")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":42}"#))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn api_json_rejects_an_empty_body_with_bad_request() {
        let response = send(
            HttpRequest::post("/json")
                .header("content-type", "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    const KEY: &str = "0193e0f4-8c5b-7d3a-9a43-0c9d1f2e3b4a";

    fn idempotent(method: &str, uri: &str, key: &str, body: &str) -> HttpRequest<Body> {
        HttpRequest::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .header("idempotency-key", key)
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    async fn hash_of(method: &str, uri: &str, body: &str) -> String {
        let response = send(idempotent(method, uri, KEY, body)).await;
        assert_eq!(response.status(), StatusCode::OK);
        body_of(response).await["hash"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[tokio::test]
    async fn idempotent_json_reads_the_body_and_the_key() {
        let response = send(idempotent("POST", "/idempotent-json", KEY, r#"{"b":1}"#)).await;

        assert_eq!(response.status(), StatusCode::OK);
        let echoed = body_of(response).await;
        assert_eq!(echoed["input"], json!({ "b": 1 }));
        assert_eq!(echoed["key"], json!(KEY));
    }

    #[tokio::test]
    async fn an_idempotent_request_reads_the_key_and_ignores_the_body() {
        let read = async |uri: &str, key: &str, body: &str| {
            let (mut parts, _) = idempotent("POST", uri, key, body).into_parts();
            IdempotentRequest::from_request_parts(&mut parts, &()).await
        };

        let first = read("/punches", KEY, "").await.unwrap().0.unwrap();
        let again = read("/punches", KEY, "not json").await.unwrap().0.unwrap();
        let elsewhere = read("/others", KEY, "").await.unwrap().0.unwrap();
        let refused = read("/punches", "not-a-uuid", "").await.unwrap_err();

        assert_eq!(first.key.to_string(), KEY);
        assert_eq!(first, again);
        assert_ne!(first.request_hash, elsewhere.request_hash);
        assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn the_request_hash_ignores_the_order_of_the_keys_at_every_level() {
        let expected = "9b771386bad64d0aa6e94a1241bb7cd6ed95f09c4354f81547209f47562a8ad4";

        for body in [
            r#"{"a":[{"c":"x","d":2}],"b":1}"#,
            r#"{ "b": 1, "a": [ { "d": 2, "c": "x" } ] }"#,
        ] {
            assert_eq!(hash_of("POST", "/idempotent-json", body).await, expected);
        }
    }

    #[tokio::test]
    async fn the_request_hash_changes_with_the_method_the_path_and_the_body() {
        let hash = hash_of("POST", "/idempotent-json", r#"{"a":[1,2]}"#).await;

        for (method, uri, body) in [
            ("PUT", "/idempotent-json", r#"{"a":[1,2]}"#),
            ("POST", "/other-idempotent-json", r#"{"a":[1,2]}"#),
            ("POST", "/idempotent-json", r#"{"a":[2,1]}"#),
            ("POST", "/idempotent-json", r#"{"a":[1,3]}"#),
        ] {
            assert_ne!(hash_of(method, uri, body).await, hash);
        }
    }

    #[tokio::test]
    async fn idempotent_json_rejects_a_malformed_key_with_bad_request() {
        for key in ["", "abc", "0193e0f4-8c5b-7d3a-9a43"] {
            let response = send(idempotent("POST", "/idempotent-json", key, "{}")).await;

            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            assert_eq!(body_of(response).await, bad_request_body());
        }
    }

    #[tokio::test]
    async fn idempotent_json_rejects_more_than_one_key_with_bad_request() {
        let mut request = idempotent("POST", "/idempotent-json", KEY, "{}");
        request
            .headers_mut()
            .append("idempotency-key", KEY.parse().unwrap());

        let response = send(request).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn idempotent_json_without_the_header_reads_the_body_and_has_no_key() {
        let response = send(
            HttpRequest::post("/idempotent-json")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"b":1}"#))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            body_of(response).await,
            json!({ "input": { "b": 1 }, "key": null, "hash": null })
        );
    }

    #[tokio::test]
    async fn idempotent_json_rejects_the_same_bodies_as_api_json_with_and_without_a_key() {
        let too_long = format!(r#"{{"name":"{}"}}"#, "a".repeat(64));
        for (content_type, body) in [
            ("application/json", r#"{"name":"#),
            ("application/json", r#"{"name":1}"#),
            ("application/json", ""),
            ("application/json", too_long.as_str()),
            ("text/plain", r#"{"name":"Maria"}"#),
        ] {
            for key in [None, Some(KEY)] {
                let mut request =
                    HttpRequest::post("/idempotent-input").header("content-type", content_type);
                if let Some(key) = key {
                    request = request.header("idempotency-key", key);
                }

                let response = send(request.body(Body::from(body.to_string())).unwrap()).await;

                assert_eq!(response.status(), StatusCode::BAD_REQUEST);
                assert_eq!(body_of(response).await, bad_request_body());
            }
        }
    }

    async fn text_of(response: Response) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn an_optional_api_json_reads_a_valid_body() {
        let response = send(
            HttpRequest::post("/optional-json")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Maria"}"#))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(text_of(response).await, "Maria");
    }

    #[tokio::test]
    async fn an_optional_api_json_without_a_body_is_none() {
        let response = send(
            HttpRequest::post("/optional-json")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(text_of(response).await, "none");
    }

    #[tokio::test]
    async fn an_optional_api_json_with_a_json_content_type_and_an_empty_body_is_none() {
        let response = send(
            HttpRequest::post("/optional-json")
                .header("content-type", "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(text_of(response).await, "none");
    }

    #[tokio::test]
    async fn an_optional_api_json_rejects_malformed_json_with_bad_request() {
        let response = send(
            HttpRequest::post("/optional-json")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"#))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn an_optional_api_json_rejects_a_body_without_a_json_content_type_with_bad_request() {
        let response = send(
            HttpRequest::post("/optional-json")
                .body(Body::from(r#"{"name":"Maria"}"#))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn an_optional_api_json_keeps_the_body_limit_of_the_route() {
        let router = Router::new().route(
            "/optional-json",
            post(echo_optional_json).layer(axum::extract::DefaultBodyLimit::max(8)),
        );
        let response = router
            .oneshot(
                HttpRequest::post("/optional-json")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"name":"Maria"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn api_query_rejects_a_missing_parameter_with_bad_request() {
        let response = send(HttpRequest::get("/query").body(Body::empty()).unwrap()).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn api_query_rejects_a_negative_page_with_bad_request() {
        let response = send(
            HttpRequest::get("/query?page=-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn api_query_reads_valid_parameters() {
        let response = send(
            HttpRequest::get("/query?page=3")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn api_query_rejects_invalid_parameters_with_bad_request() {
        let response = send(
            HttpRequest::get("/query?page=abc")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn api_path_rejects_an_invalid_uuid_with_bad_request() {
        let response = send(
            HttpRequest::get("/path/not-a-uuid")
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn api_path_reads_a_valid_uuid() {
        let id = Uuid::now_v7();
        let response = send(
            HttpRequest::get(format!("/path/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn caller_extractor_reads_the_extensions() {
        let mut request = HttpRequest::get("/caller").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::Anonymous));

        let response = send(request).await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn caller_extractor_fails_with_internal_error_when_missing() {
        let response = send(HttpRequest::get("/caller").body(Body::empty()).unwrap()).await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn actor_extractor_reads_the_extensions() {
        let company_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let mut request = HttpRequest::get("/actor").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::User(user_id)));
        request.extensions_mut().insert(Actor::user(
            None,
            user_id,
            company_id,
            true,
            BTreeSet::new(),
        ));

        let response = send(request).await;

        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(bytes, company_id.to_string());
    }

    #[tokio::test]
    async fn actor_extractor_marks_the_actor_as_used() {
        let user_id = Uuid::now_v7();
        let actor_use = ActorUse::default();
        let mut request = HttpRequest::get("/actor").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::User(user_id)));
        request.extensions_mut().insert(Actor::user(
            None,
            user_id,
            Uuid::now_v7(),
            true,
            BTreeSet::new(),
        ));
        request.extensions_mut().insert(actor_use.clone());

        send(request).await;

        assert!(actor_use.is_used());
    }

    #[tokio::test]
    async fn a_route_that_takes_only_the_caller_leaves_the_actor_unused() {
        let user_id = Uuid::now_v7();
        let actor_use = ActorUse::default();
        let mut request = HttpRequest::get("/caller").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::User(user_id)));
        request.extensions_mut().insert(Actor::user(
            None,
            user_id,
            Uuid::now_v7(),
            true,
            BTreeSet::new(),
        ));
        request.extensions_mut().insert(actor_use.clone());

        send(request).await;

        assert!(!actor_use.is_used());
    }

    #[tokio::test]
    async fn actor_extractor_answers_401_for_an_anonymous_caller() {
        let mut request = HttpRequest::get("/actor").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::Anonymous));

        let response = send(request).await;

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "unauthenticated", "message": "Faça login para continuar." } })
        );
    }

    #[tokio::test]
    async fn actor_extractor_answers_company_required_for_integration_and_system_callers() {
        for kind in [CallerKind::Integration(Uuid::now_v7()), CallerKind::System] {
            let mut request = HttpRequest::get("/actor").body(Body::empty()).unwrap();
            request.extensions_mut().insert(Caller::new(None, kind));

            let response = send(request).await;

            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            assert_eq!(
                body_of(response).await,
                json!({ "error": { "code": "company_required", "message": "Selecione uma companhia." } })
            );
        }
    }

    #[tokio::test]
    async fn actor_extractor_fails_with_internal_error_without_a_caller() {
        let response = send(HttpRequest::get("/actor").body(Body::empty()).unwrap()).await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "internal", "message": "Erro interno. Tente novamente." } })
        );
    }

    #[tokio::test]
    async fn caller_extractor_hands_over_the_caller_of_the_request() {
        let user_id = Uuid::now_v7();
        let mut request = HttpRequest::get("/caller").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::User(user_id)));

        let response = send(request).await;

        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(bytes, format!("{:?}", CallerKind::User(user_id)));
    }

    #[tokio::test]
    async fn error_response_carries_the_given_status_code_and_message() {
        let response = error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_requests",
            "Aguarde.",
        );

        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "too_many_requests", "message": "Aguarde." } })
        );
    }

    #[tokio::test]
    async fn error_body_without_a_field_never_serializes_one() {
        let body =
            serde_json::to_value(ErrorBody::new("not_found", "Registro não encontrado.")).unwrap();

        assert!(body["error"].get("field").is_none());
        assert!(
            serde_json::from_value::<ErrorBody>(body)
                .unwrap()
                .error
                .field
                .is_none()
        );
    }

    #[test]
    fn error_body_leaves_out_every_period_close_field_it_does_not_set() {
        let body = serde_json::to_value(ErrorBody::new("conflict", "Conflito.")).unwrap();

        assert_eq!(
            body,
            json!({ "error": { "code": "conflict", "message": "Conflito." } })
        );
    }

    #[test]
    fn a_period_closed_body_carries_its_scope_month_and_account() {
        let account_id = Uuid::nil();
        let mut body = ErrorBody::new("period_closed", "Conta fechada.");
        body.error.scope = Some(PeriodScope::Account);
        body.error.month = Some("2026-10".to_string());
        body.error.account_id = Some(account_id);

        let value = serde_json::to_value(&body).unwrap();

        assert_eq!(
            value,
            json!({ "error": {
                "code": "period_closed",
                "message": "Conta fechada.",
                "scope": "account",
                "month": "2026-10",
                "account_id": account_id,
            } })
        );
        assert_eq!(serde_json::from_value::<ErrorBody>(value).unwrap(), body);
    }

    #[test]
    fn every_period_scope_has_its_wire_name() {
        for (scope, name) in [
            (PeriodScope::Account, "account"),
            (PeriodScope::Month, "month"),
            (PeriodScope::Intercompany, "intercompany"),
        ] {
            assert_eq!(serde_json::to_value(scope).unwrap(), json!(name));
            assert_eq!(
                serde_json::from_value::<PeriodScope>(json!(name)).unwrap(),
                scope
            );
        }
    }

    #[test]
    fn the_close_refusals_carry_open_accounts_and_differences() {
        let id = Uuid::nil();
        let mut body = ErrorBody::new("month_accounts_open", "Ainda há contas abertas.");
        body.error.open_accounts = Some(vec![ErrorOpenAccount {
            id,
            name: "Caixa da balança".to_string(),
        }]);
        body.error.differences = Some(3);
        body.error.difference_cents = Some(-12_050);

        let value = serde_json::to_value(&body).unwrap();

        assert_eq!(
            value["error"]["open_accounts"],
            json!([{ "id": id, "name": "Caixa da balança" }])
        );
        assert_eq!(value["error"]["differences"], json!(3));
        assert_eq!(value["error"]["difference_cents"], json!(-12_050));
        assert_eq!(serde_json::from_value::<ErrorBody>(value).unwrap(), body);
    }

    #[tokio::test]
    async fn actor_extractor_answers_company_required_for_a_user_without_company() {
        let mut request = HttpRequest::get("/actor").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::User(Uuid::now_v7())));

        let response = send(request).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            body_of(response).await,
            json!({ "error": { "code": "company_required", "message": "Selecione uma companhia." } })
        );
    }

    fn user_request_with(rejection: CompanyRejection) -> HttpRequest<Body> {
        let mut request = HttpRequest::get("/actor").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::User(Uuid::now_v7())));
        request.extensions_mut().insert(rejection);
        request
    }

    #[tokio::test]
    async fn actor_extractor_answers_403_to_a_user_who_is_not_a_member_of_the_header_company() {
        let response = send(user_request_with(CompanyRejection::NotAMember)).await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(body_of(response).await["error"]["code"], "forbidden");
    }

    #[tokio::test]
    async fn actor_extractor_answers_400_to_a_company_header_that_is_not_a_uuid() {
        let response = send(user_request_with(CompanyRejection::MalformedHeader)).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_of(response).await, bad_request_body());
    }

    #[tokio::test]
    async fn a_company_rejection_does_not_stop_a_route_that_takes_only_the_caller() {
        let mut request = user_request_with(CompanyRejection::NotAMember);
        *request.uri_mut() = "/caller".parse().unwrap();

        let response = send(request).await;

        assert_eq!(response.status(), StatusCode::OK);
    }
}
