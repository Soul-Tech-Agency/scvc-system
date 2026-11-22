use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{ActorKindData, State as AuditState};
use crate::application::repositories::traits::request_record_repository::RequestRecordFilter;
use crate::application::usecases::request_record::get::GetRequestRecordRequest;
use crate::application::usecases::request_record::list::ListRequestRecordsRequest;
use crate::enterprise::entities::RequestRecord;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListRequestRecordsQuery {
    pub(crate) page: Option<u32>,
    pub(crate) per_page: Option<u32>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) actor_id: Option<Uuid>,
    pub(crate) route: Option<String>,
    pub(crate) method: Option<String>,
    pub(crate) status: Option<i16>,
    pub(crate) request_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct RequestRecordData {
    id: Uuid,
    request_id: Uuid,
    company_id: Option<Uuid>,
    actor_kind: ActorKindData,
    actor_id: Option<Uuid>,
    #[schema(nullable)]
    actor_name: Option<String>,
    method: String,
    route: String,
    #[schema(value_type = Object)]
    params: serde_json::Value,
    status: i16,
    duration_ms: i32,
    ip: Option<String>,
    user_agent: Option<String>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

impl RequestRecordData {
    fn new(record: &RequestRecord, actor_name: Option<String>) -> Self {
        Self {
            id: record.id(),
            request_id: record.request_id(),
            company_id: record.company_id(),
            actor_kind: record.actor_kind().into(),
            actor_id: record.actor_id(),
            actor_name,
            method: record.method().to_string(),
            route: record.route().to_string(),
            params: record.params().clone(),
            status: record.status(),
            duration_ms: record.duration_ms(),
            ip: record.ip().map(str::to_string),
            user_agent: record.user_agent().map(str::to_string),
            occurred_at: record.occurred_at(),
            anonymized_at: record.anonymized_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct RequestRecordResponse {
    data: RequestRecordData,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct RequestRecordListResponse {
    data: Vec<RequestRecordData>,
    meta: PageMeta,
}

#[utoipa::path(
    get,
    path = "/request-records",
    tag = "audit",
    params(ListRequestRecordsQuery),
    responses(
        (status = 200, description = "Os registros de requisições da empresa ativa", body = RequestRecordListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): AuditState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListRequestRecordsQuery>,
) -> Result<ApiJson<RequestRecordListResponse>, UseCaseError> {
    let response = usecases
        .list_request_records
        .handle(
            &actor,
            ListRequestRecordsRequest {
                filter: RequestRecordFilter {
                    from: query.from,
                    to: query.to,
                    actor_id: query.actor_id,
                    route: query.route,
                    method: query.method,
                    status: query.status,
                    request_id: query.request_id,
                },
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(RequestRecordListResponse {
        data: response
            .data
            .iter()
            .map(|record| {
                let name = record
                    .actor_id()
                    .and_then(|id| response.actor_names.get(&id).cloned());
                RequestRecordData::new(record, name)
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/request-records/{id}",
    tag = "audit",
    params(("id" = Uuid, Path, description = "Id do registro de requisição")),
    responses(
        (status = 200, description = "O registro de requisição", body = RequestRecordResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): AuditState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<RequestRecordResponse>, UseCaseError> {
    let response = usecases
        .get_request_record
        .handle(&actor, GetRequestRecordRequest { id })
        .await?;
    Ok(ApiJson(RequestRecordResponse {
        data: RequestRecordData::new(&response.data, response.actor_name),
    }))
}
