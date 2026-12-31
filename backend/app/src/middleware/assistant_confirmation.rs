use std::sync::Arc;

use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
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
    let former_ids = former_employee_partner_ids(pool, company_id).await?;
    party::find_employee_partners(pool, company_id, &former_ids).await
}

/// The partners with any employee record or any employee payment.
pub async fn former_employee_partner_ids(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    let mut ids = staff::find_employee_partner_ids(pool, company_id).await?;
    ids.extend(finance::find_employee_payment_partner_ids(pool, company_id).await?);
    Ok(ids)
}

fn ids_in(value: &Value, ids: &mut Vec<Uuid>) {
    match value {
        Value::String(text) => ids.extend(Uuid::parse_str(text).ok()),
        Value::Array(items) => items.iter().for_each(|item| ids_in(item, ids)),
        Value::Object(fields) => fields.values().for_each(|field| ids_in(field, ids)),
        _ => {}
    }
}

/// A write the assistant never runs (#111, AC-8c), in every scope: one that makes an employee or
/// names one anywhere in its path or body, one on a payroll title or its settlements, or that
/// links a document to one, one that sets a category's `is_payroll`, or a title, an input
/// purchase, a transaction or a drying cost item in a payroll category; and one on a title made
/// elsewhere when the scope doesn't follow the member.
async fn refused(
    pool: &PgPool,
    actor: &Actor,
    scope: Scope,
    path: &str,
    body: &Value,
) -> Result<bool, RepositoryError> {
    if body["types"]
        .as_array()
        .is_some_and(|types| types.iter().any(|kind| kind == "employee"))
    {
        return Ok(true);
    }
    let company_id = actor.company_id();
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    let id_of = |value: &Value| value.as_str().and_then(|id| Uuid::parse_str(id).ok());
    let mut ids: Vec<Uuid> = segments
        .iter()
        .filter_map(|segment| Uuid::parse_str(segment).ok())
        .collect();
    ids_in(body, &mut ids);
    match segments.as_slice() {
        ["categories", ..] if body.get("is_payroll").is_some() => return Ok(true),
        ["titles" | "input-purchases" | "transactions" | "drying", ..] => {
            let categories: Vec<Uuid> = body["items"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|item| &item["category_id"])
                .chain([&body["category_id"]])
                .filter_map(id_of)
                .collect();
            if !categories.is_empty() {
                let payroll = finance::find_payroll_category_ids(pool, company_id).await?;
                if categories.iter().any(|id| payroll.contains(id)) {
                    return Ok(true);
                }
            }
        }
        _ => {}
    }
    if ids.is_empty() {
        return Ok(false);
    }
    let payroll = finance::find_payroll_record_ids(pool, company_id).await?;
    if ids.iter().any(|id| payroll.contains(id)) {
        return Ok(true);
    }
    let mut title_ids: Vec<Uuid> = Vec::new();
    match segments.as_slice() {
        ["titles", id] => title_ids.extend(Uuid::parse_str(id).ok()),
        ["settlements"] => title_ids.extend(id_of(&body["title_id"])),
        ["settlements", id] => {
            if let Ok(id) = Uuid::parse_str(id) {
                title_ids.extend(finance::find_settlement_title_id(pool, company_id, id).await?);
            }
        }
        ["documents", _, "links"] => {
            for link in body["links"].as_array().into_iter().flatten() {
                let Some(id) = id_of(&link["id"]) else {
                    continue;
                };
                if link["target"] == "settlement" {
                    title_ids
                        .extend(finance::find_settlement_title_id(pool, company_id, id).await?);
                } else {
                    title_ids.push(id);
                }
            }
        }
        _ => {}
    }
    let edits_a_title = matches!(segments.as_slice(), ["titles", _]);
    for title_id in title_ids {
        match finance::find_title_partner_id(pool, company_id, title_id).await? {
            Some((_, origin)) if origin == "employee_payment" => return Ok(true),
            Some((_, origin))
                if edits_a_title && origin != "manual" && !scope.follows_the_member() =>
            {
                return Ok(true);
            }
            title => ids.extend(title.and_then(|(partner_id, _)| partner_id)),
        }
    }
    let employees = employee_partner_ids(pool, company_id).await?;
    Ok(ids
        .iter()
        .any(|id| employees.iter().any(|partner| partner.id == *id)))
}

/// The mark of an answer that only repeats a finished item's stored one: nothing ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replayed;

#[derive(Clone)]
pub struct ConfirmationGate {
    pool: PgPool,
    operations: Arc<Operations>,
    app_url: Arc<str>,
}

impl ConfirmationGate {
    pub fn new(pool: PgPool, operations: Arc<Operations>, app_url: &str) -> Self {
        Self {
            pool,
            operations,
            app_url: app_url.into(),
        }
    }
}

async fn needs_approval(
    pool: &PgPool,
    company_id: Uuid,
    operation_id: &str,
    parameters: &crate::assistant_operations::Parameters,
) -> Result<bool, RepositoryError> {
    if !fiscal::sends_to_sefaz(operation_id) {
        return Ok(false);
    }
    let invoice_id = parameters.get("id").and_then(|id| Uuid::parse_str(id).ok());
    let environment =
        fiscal::assistant_write_environment(pool, company_id, operation_id, invoice_id).await?;
    Ok(environment != Some(fiscal::NfeEnvironment::Homologation))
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

type Checked = Vec<(Arc<Operation>, Parameters)>;

fn check_items(
    operations: &Operations,
    actor: &Actor,
    scope: Scope,
    connection_id: Uuid,
    body: &Value,
) -> Result<Checked, Refusal> {
    let items = body["items"].as_array().ok_or(Refusal::Closed)?;
    if items.len() > auth::ASSISTANT_CONFIRMATION_MAX_ITEMS {
        return Err(Refusal::TooManyItems);
    }
    let mut checked = Vec::with_capacity(items.len());
    for item in items {
        let (Some(method), Some(path)) = (item["method"].as_str(), item["path"].as_str()) else {
            return Err(Refusal::Closed);
        };
        let route = path.split_once('?').map_or(path, |(route, _)| route);
        let (operation, parameters) = operations.of_path(method, route).ok_or(Refusal::Closed)?;
        let body = item.get("body").unwrap_or(&Value::Null);
        assistant_gate::check_write(scope, connection_id, &operation, &parameters, body)?;
        assistant_gate::check_member(actor, &operation)?;
        checked.push((operation, parameters));
    }
    Ok(checked)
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
    let checked = match check_items(&gate.operations, actor, call.scope, connection_id, &body) {
        Ok(checked) => checked,
        Err(refusal) => return refusal.into_response(),
    };
    // Salary terms first (ADR 0015, ruling (a) on M-1): an item that writes a salaried
    // employee is refused before any approval is considered, so ApprovalRequired never
    // reaches a salary write. The execution path checks it again (`gate`).
    for (operation, parameters) in &checked {
        match salary_terms_refused(&gate.pool, actor, operation, parameters).await {
            Ok(false) => {}
            Ok(true) => return Refusal::EmployeeSalary.into_response(),
            Err(error) => return UseCaseError::Repository(error).into_response(),
        }
    }
    let mut approval = false;
    for (operation, parameters) in &checked {
        match needs_approval(&gate.pool, actor.company_id(), &operation.id, parameters).await {
            Ok(needed) => approval |= needed,
            Err(error) => return UseCaseError::Repository(error).into_response(),
        }
    }
    let mut request = Request::from_parts(parts, Body::from(bytes));
    if approval {
        request.extensions_mut().insert(auth::ApprovalRequired);
    }
    next.run(request).await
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
    match refused(&gate.pool, &actor, call.scope, parts.uri.path(), &json).await {
        Ok(false) => {}
        Ok(true) => return UseCaseError::Forbidden("assistant").into_response(),
        Err(error) => return UseCaseError::Repository(error).into_response(),
    }
    if let Err(refusal) = assistant_gate::check_member(&actor, &call.operation) {
        return refusal.into_response();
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
    let claimed = auth::claim_confirmed_item(
        pool,
        &gate.app_url,
        &actor,
        header,
        parts.method.as_str(),
        path,
        &bytes,
    )
    .await;
    let run = match claimed {
        Err(error) => return error.into_response(),
        Ok(auth::ConfirmedItem::Replay { status, response }) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
            return (status, Extension(Replayed), Json(response)).into_response();
        }
        Ok(auth::ConfirmedItem::AwaitingApproval { message, url }) => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({ "error": {
                    "code": "confirmation_awaiting_approval",
                    "message": message,
                    "url": url,
                } })),
            )
                .into_response();
        }
        Ok(auth::ConfirmedItem::Unknown) => {
            return error_response(
                StatusCode::NOT_FOUND,
                "confirmation_unknown",
                "Registro não encontrado.",
            );
        }
        Ok(auth::ConfirmedItem::Run(run)) => run,
    };
    let mut request = Request::from_parts(parts, Body::from(bytes));
    request
        .extensions_mut()
        .insert(shared_kernel::AssistantConfirmation(run.confirmation_id));
    let response = next.run(request).await;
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
