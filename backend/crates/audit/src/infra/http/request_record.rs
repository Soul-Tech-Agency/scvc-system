use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::AuditState;
use super::common::ActorKindData;
use crate::application::usecases::Named;
use crate::application::usecases::request_record::get::GetRequestRecordRequest;
use crate::application::usecases::request_record::list::ListRequestRecordsRequest;
use crate::enterprise::entities::request_record::RequestRecord;

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestRecordData {
    id: Uuid,
    request_id: Uuid,
    actor_kind: ActorKindData,
    #[schema(required = true)]
    actor_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    actor_name: Option<String>,
    #[schema(example = "GET")]
    method: String,
    #[schema(example = "/partners/{id}")]
    route: String,
    #[schema(value_type = Object, example = json!({ "path": { "id": "0199e3c4-5b1a-7c2d-9e8f-1a2b3c4d5e6f" }, "query": {} }))]
    params: serde_json::Value,
    #[schema(example = 200)]
    status: i16,
    #[schema(example = 42)]
    duration_ms: i32,
    #[schema(required = true)]
    assistant_connection_id: Option<Uuid>,
    #[schema(required = true, example = "203.0.113.7")]
    ip: Option<String>,
    #[schema(required = true)]
    user_agent: Option<String>,
    occurred_at: DateTime<Utc>,
    #[schema(required = true)]
    anonymized_at: Option<DateTime<Utc>>,
}

impl From<&Named<RequestRecord>> for RequestRecordData {
    fn from(named: &Named<RequestRecord>) -> Self {
        let record = &named.record;
        Self {
            id: record.id(),
            request_id: record.request_id(),
            actor_kind: record.actor_kind().into(),
            actor_id: record.actor_id(),
            actor_name: named.actor_name.clone(),
            method: record.method().to_string(),
            route: record.route().to_string(),
            params: record.params().clone(),
            status: record.status(),
            duration_ms: record.duration_ms(),
            assistant_connection_id: record.assistant_connection_id(),
            ip: record.ip().map(str::to_string),
            user_agent: record.user_agent().map(str::to_string),
            occurred_at: record.occurred_at(),
            anonymized_at: record.anonymized_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestRecordSummaryData {
    id: Uuid,
    request_id: Uuid,
    actor_kind: ActorKindData,
    #[schema(required = true)]
    actor_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    actor_name: Option<String>,
    #[schema(example = "GET")]
    method: String,
    #[schema(example = "/partners/{id}")]
    route: String,
    #[schema(example = 200)]
    status: i16,
    #[schema(example = 42)]
    duration_ms: i32,
    #[schema(required = true)]
    assistant_connection_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    #[schema(required = true)]
    anonymized_at: Option<DateTime<Utc>>,
}

impl From<&Named<RequestRecord>> for RequestRecordSummaryData {
    fn from(named: &Named<RequestRecord>) -> Self {
        let record = &named.record;
        Self {
            id: record.id(),
            request_id: record.request_id(),
            actor_kind: record.actor_kind().into(),
            actor_id: record.actor_id(),
            actor_name: named.actor_name.clone(),
            method: record.method().to_string(),
            route: record.route().to_string(),
            status: record.status(),
            duration_ms: record.duration_ms(),
            assistant_connection_id: record.assistant_connection_id(),
            occurred_at: record.occurred_at(),
            anonymized_at: record.anonymized_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestRecordBody {
    data: RequestRecordData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestRecordListBody {
    data: Vec<RequestRecordSummaryData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RequestRecordListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "2026-10-15T00:00:00-03:00")]
    from: Option<DateTime<Utc>>,
    #[param(example = "2026-10-15T23:59:59-03:00")]
    to: Option<DateTime<Utc>>,
    actor_id: Option<Uuid>,
    #[param(example = "/partners/{id}")]
    route: Option<String>,
    #[param(example = "GET")]
    method: Option<String>,
    #[param(minimum = 100, maximum = 599, example = 403)]
    status: Option<u16>,
    assistant_connection_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/request-records",
    operation_id = "audit_request_record_list",
    tag = "audit",
    security(("session" = []), ("integration_key" = [])),
    params(
        RequestRecordListQuery,
    ),
    responses(
        (status = 200, description = "The company's request records, newest first (`occurred_at`, then `id`), without the IP and the user agent, which only the record itself shows. `from` and `to` are ISO 8601 times with an offset (`+` encoded as `%2B`), both included and both optional; `route` matches the whole template as stored, `method` any case", body = RequestRecordListBody),
        (status = 400, description = "Malformed query, such as a time without its offset (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `request_record:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, period (`to` before `from`), or filter (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): AuditState,
    actor: Actor,
    ApiQuery(query): ApiQuery<RequestRecordListQuery>,
) -> Result<Json<RequestRecordListBody>, UseCaseError> {
    let response = usecases
        .list_request_records
        .handle(
            &actor,
            ListRequestRecordsRequest {
                page: query.page,
                per_page: query.per_page,
                from: query.from,
                to: query.to,
                actor_id: query.actor_id,
                route: query.route,
                method: query.method,
                status: query.status,
                assistant_connection_id: query.assistant_connection_id,
            },
        )
        .await?;

    Ok(Json(RequestRecordListBody {
        data: response
            .data
            .iter()
            .map(RequestRecordSummaryData::from)
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/request-records/{id}",
    operation_id = "audit_request_record_get",
    tag = "audit",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The request record's id"),
    ),
    responses(
        (status = 200, description = "The request record, with the IP and the user agent (`null` once anonymized)", body = RequestRecordBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `request_record:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such record in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): AuditState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<RequestRecordBody>, UseCaseError> {
    let response = usecases
        .get_request_record
        .handle(&actor, GetRequestRecordRequest { id })
        .await?;

    Ok(Json(RequestRecordBody {
        data: RequestRecordData::from(&response.data),
    }))
}
