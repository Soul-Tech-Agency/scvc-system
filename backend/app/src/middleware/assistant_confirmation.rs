use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use shared_kernel::http::error_response;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

const MAX_BODY: usize = 1024 * 1024;

pub async fn employee_partner_ids(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<party::EmployeePartner>, RepositoryError> {
    let mut former_ids = staff::find_employee_partner_ids(pool, company_id).await?;
    former_ids.extend(finance::find_employee_payment_partner_ids(pool, company_id).await?);
    party::find_employee_partners(pool, company_id, &former_ids).await
}

fn assistant_of(request: &Request) -> Option<Actor> {
    let actor = request.extensions().get::<Actor>()?;
    actor.caller().assistant_connection_id()?;
    Some(actor.clone())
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

pub async fn gate(State(pool): State<PgPool>, request: Request, next: Next) -> Response {
    let Some(actor) = assistant_of(&request) else {
        return next.run(request).await;
    };
    if matches!(*request.method(), Method::GET | Method::HEAD)
        || request.uri().path() == auth::CONFIRMATIONS_PATH
    {
        return next.run(request).await;
    }
    if !auth::is_assistant_write(request.method().as_str(), request.uri().path()) {
        return UseCaseError::Forbidden("assistant").into_response();
    }
    let (parts, body) = request.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_BODY).await else {
        return error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "payload_too_large",
            "O pedido é grande demais.",
        );
    };
    let json: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    match refused(&pool, &actor, parts.uri.path(), &json).await {
        Ok(false) => {}
        Ok(true) => return UseCaseError::Forbidden("assistant").into_response(),
        Err(error) => return UseCaseError::Repository(error).into_response(),
    }
    let header = parts
        .headers
        .get(auth::CONFIRMATION_HEADER)
        .and_then(|value| value.to_str().ok());
    let path = parts
        .uri
        .path_and_query()
        .map_or(parts.uri.path(), |path| path.as_str());
    let claimed =
        auth::claim_confirmed_item(&pool, &actor, header, parts.method.as_str(), path, &bytes)
            .await;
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
        auth::finish_confirmed_item(&pool, &actor, run, parts.status.as_u16(), &answer).await
    {
        tracing::error!(error = %error, "assistant confirmation not finished");
    }
    Response::from_parts(parts, Body::from(answer))
}
