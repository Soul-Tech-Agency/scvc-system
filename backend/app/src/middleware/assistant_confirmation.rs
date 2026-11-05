use std::sync::Arc;

use axum::Json;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use shared_kernel::http::error_response;
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::assistant_gate::{self, CONFIRMATION_REGISTER, Refusal, Scope};
use crate::assistant_operations::{Class, Operation, Operations, Parameters};
use crate::middleware::caller::{AssistantCall, ConnectionCompanies};

const MAX_BODY: usize = 1024 * 1024;

pub async fn employee_partner_ids(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<party::EmployeePartner>, RepositoryError> {
    let mut former_ids = staff::find_employee_partner_ids(pool, company_id).await?;
    former_ids.extend(finance::find_employee_payment_partner_ids(pool, company_id).await?);
    party::find_employee_partners(pool, company_id, &former_ids).await
}

async fn refused(
    pool: &PgPool,
    actor: &Actor,
    path: &str,
    body: &Value,
) -> Result<bool, RepositoryError> {
    if body["types"]
        .as_array()
        .is_some_and(|types| types.iter().any(|kind| kind == "employee"))
    {
        return Ok(true);
    }
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    let target = match segments.as_slice() {
        ["titles"] => body["partner_id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok()),
        ["titles", id] => match Uuid::parse_str(id) {
            Ok(id) => match finance::find_title_partner_id(pool, actor.company_id(), id).await? {
                Some((_, origin)) if origin != "manual" => return Ok(true),
                title => title.map(|(partner_id, _)| partner_id),
            },
            Err(_) => None,
        },
        ["partners", id] => Uuid::parse_str(id).ok(),
        _ => None,
    };
    let Some(target) = target else {
        return Ok(false);
    };
    Ok(employee_partner_ids(pool, actor.company_id())
        .await?
        .iter()
        .any(|partner| partner.id == target))
}

#[derive(Clone)]
pub struct ConfirmationGate {
    pool: PgPool,
    operations: Arc<Operations>,
}

impl ConfirmationGate {
    pub fn new(pool: PgPool, operations: Arc<Operations>) -> Self {
        Self { pool, operations }
    }
}

fn too_large() -> Response {
    error_response(
        StatusCode::PAYLOAD_TOO_LARGE,
        "payload_too_large",
        "O pedido é grande demais.",
    )
}

fn bad_request() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "bad_request",
        "Requisição inválida.",
    )
}

async fn read_body(request: Request) -> Option<(Parts, Bytes)> {
    let (parts, body) = request.into_parts();
    let bytes = to_bytes(body, MAX_BODY).await.ok()?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Some((parts, Bytes::new()));
    }
    Some((parts, bytes))
}

fn json_of(bytes: &[u8]) -> Option<Value> {
    if bytes.is_empty() {
        return Some(Value::Null);
    }
    serde_json::from_slice(bytes).ok()
}

/// Whether the call targets an employee with salary terms. Works on the operation and
/// parameters already resolved; a target that cannot be read is refused (fail closed).
async fn salary_terms_refused(
    pool: &PgPool,
    actor: &Actor,
    operation: &Operation,
    parameters: &Parameters,
) -> Result<bool, RepositoryError> {
    let employee = match assistant_gate::employee_of_salary_target(operation, parameters) {
        Ok(None) => return Ok(false),
        Ok(Some(employee)) => employee,
        Err(_) => return Ok(true),
    };
    Ok(
        !staff::find_employee_salary_flags(pool, actor.company_id(), &[employee])
            .await?
            .is_empty(),
    )
}

fn check_items(
    operations: &Operations,
    actor: &Actor,
    scope: Scope,
    connection_id: Uuid,
    body: &Value,
) -> Result<(), Refusal> {
    let items = body["items"].as_array().ok_or(Refusal::Closed)?;
    if items.len() > auth::ASSISTANT_CONFIRMATION_MAX_ITEMS {
        return Err(Refusal::TooManyItems);
    }
    for item in items {
        let (Some(method), Some(path)) = (item["method"].as_str(), item["path"].as_str()) else {
            return Err(Refusal::Closed);
        };
        let route = path.split_once('?').map_or(path, |(route, _)| route);
        let (operation, parameters) = operations.of_path(method, route).ok_or(Refusal::Closed)?;
        let body = item.get("body").unwrap_or(&Value::Null);
        assistant_gate::check_write(scope, connection_id, &operation, &parameters, body)?;
        assistant_gate::check_member(actor, &operation)?;
    }
    Ok(())
}

async fn register(
    gate: &ConfirmationGate,
    actor: &Actor,
    call: &AssistantCall,
    connection_id: Uuid,
    request: Request,
    next: Next,
) -> Response {
    let Some((parts, bytes)) = read_body(request).await else {
        return too_large();
    };
    let Ok(body) = serde_json::from_slice::<Value>(&bytes) else {
        return Refusal::Closed.into_response();
    };
    if let Err(refusal) = check_items(&gate.operations, actor, call.scope, connection_id, &body) {
        return refusal.into_response();
    }
    for item in body["items"].as_array().into_iter().flatten() {
        let (Some(method), Some(path)) = (item["method"].as_str(), item["path"].as_str()) else {
            return Refusal::Closed.into_response();
        };
        let route = path.split_once('?').map_or(path, |(route, _)| route);
        let Some((operation, parameters)) = gate.operations.of_path(method, route) else {
            return Refusal::Closed.into_response();
        };
        match salary_terms_refused(&gate.pool, actor, &operation, &parameters).await {
            Ok(false) => {}
            Ok(true) => return Refusal::EmployeeSalary.into_response(),
            Err(error) => return UseCaseError::Repository(error).into_response(),
        }
    }
    next.run(Request::from_parts(parts, Body::from(bytes)))
        .await
}

pub async fn gate(State(gate): State<ConfirmationGate>, request: Request, next: Next) -> Response {
    let Some(connection_id) = request
        .extensions()
        .get::<Caller>()
        .and_then(Caller::assistant_connection_id)
    else {
        return next.run(request).await;
    };
    if request.extensions().get::<ConnectionCompanies>().is_some() {
        return next.run(request).await;
    }
    let Some(actor) = request.extensions().get::<Actor>().cloned() else {
        return Refusal::Closed.into_response();
    };
    let Some(call) = request.extensions().get::<AssistantCall>().cloned() else {
        return Refusal::Closed.into_response();
    };
    if call.operation.class == Class::Internal && call.operation.id == CONFIRMATION_REGISTER {
        return register(&gate, &actor, &call, connection_id, request, next).await;
    }
    if !assistant_gate::is_write(call.operation.class) {
        return next.run(request).await;
    }
    let Some((parts, bytes)) = read_body(request).await else {
        return too_large();
    };
    let Some(json) = json_of(&bytes) else {
        return bad_request();
    };
    if let Err(refusal) = assistant_gate::check_write(
        call.scope,
        connection_id,
        &call.operation,
        &call.parameters,
        &json,
    ) {
        return refusal.into_response();
    }
    match salary_terms_refused(&gate.pool, &actor, &call.operation, &call.parameters).await {
        Ok(false) => {}
        Ok(true) => return Refusal::EmployeeSalary.into_response(),
        Err(error) => return UseCaseError::Repository(error).into_response(),
    }
    if !call.scope.follows_the_member() {
        match refused(&gate.pool, &actor, parts.uri.path(), &json).await {
            Ok(false) => {}
            Ok(true) => return UseCaseError::Forbidden("assistant").into_response(),
            Err(error) => return UseCaseError::Repository(error).into_response(),
        }
    }
    let pool = &gate.pool;
    let header = parts
        .headers
        .get(auth::CONFIRMATION_HEADER)
        .and_then(|value| value.to_str().ok());
    let path = parts
        .uri
        .path_and_query()
        .map_or(parts.uri.path(), |path| path.as_str());
    let claimed =
        auth::claim_confirmed_item(pool, &actor, header, parts.method.as_str(), path, &bytes).await;
    let run = match claimed {
        Err(error) => return error.into_response(),
        Ok(auth::ConfirmedItem::Replay { status, response }) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
            return (status, Json(response)).into_response();
        }
        Ok(auth::ConfirmedItem::Run(run)) => run,
    };
    let response = next
        .run(Request::from_parts(parts, Body::from(bytes)))
        .await;
    let (parts, body) = response.into_parts();
    let Ok(answer) = to_bytes(body, usize::MAX).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if let Err(error) =
        auth::finish_confirmed_item(pool, &actor, run, parts.status.as_u16(), &answer).await
    {
        tracing::error!(error = %error, "assistant confirmation not finished");
    }
    Response::from_parts(parts, Body::from(answer))
}
