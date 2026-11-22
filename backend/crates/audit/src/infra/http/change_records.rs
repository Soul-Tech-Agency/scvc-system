use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{ActorKindData, State as AuditState};
use crate::application::repositories::traits::change_record_repository::ChangeRecordFilter;
use crate::application::usecases::change_record::get::GetChangeRecordRequest;
use crate::application::usecases::change_record::list::ListChangeRecordsRequest;
use crate::enterprise::entities::ChangeRecord;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListChangeRecordsQuery {
    pub(crate) page: Option<u32>,
    pub(crate) per_page: Option<u32>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) actor_id: Option<Uuid>,
    pub(crate) action: Option<String>,
    pub(crate) entity: Option<String>,
    pub(crate) entity_id: Option<Uuid>,
    pub(crate) request_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ChangeRecordData {
    id: Uuid,
    request_id: Option<Uuid>,
    company_id: Option<Uuid>,
    actor_kind: ActorKindData,
    actor_id: Option<Uuid>,
    #[schema(nullable)]
    actor_name: Option<String>,
    action: String,
    entity: String,
    entity_id: Uuid,
    #[schema(value_type = Option<Object>, nullable)]
    before: Option<serde_json::Value>,
    #[schema(value_type = Option<Object>, nullable)]
    after: Option<serde_json::Value>,
    personal_fields: Vec<String>,
    subject_ids: Vec<Uuid>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

impl ChangeRecordData {
    fn new(record: &ChangeRecord, actor_name: Option<String>) -> Self {
        Self {
            id: record.id(),
            request_id: record.request_id(),
            company_id: record.company_id(),
            actor_kind: record.actor_kind().into(),
            actor_id: record.actor_id(),
            actor_name,
            action: record.action().to_string(),
            entity: record.entity().to_string(),
            entity_id: record.entity_id(),
            before: record.before().cloned(),
            after: record.after().cloned(),
            personal_fields: record.personal_fields().to_vec(),
            subject_ids: record.subject_ids().to_vec(),
            occurred_at: record.occurred_at(),
            anonymized_at: record.anonymized_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ChangeRecordResponse {
    data: ChangeRecordData,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ChangeRecordListResponse {
    data: Vec<ChangeRecordData>,
    meta: PageMeta,
}

#[utoipa::path(
    get,
    path = "/change-records",
    tag = "audit",
    params(ListChangeRecordsQuery),
    responses(
        (status = 200, description = "Os registros de alterações da empresa ativa", body = ChangeRecordListResponse),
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
    ApiQuery(query): ApiQuery<ListChangeRecordsQuery>,
) -> Result<ApiJson<ChangeRecordListResponse>, UseCaseError> {
    let response = usecases
        .list_change_records
        .handle(
            &actor,
            ListChangeRecordsRequest {
                filter: ChangeRecordFilter {
                    from: query.from,
                    to: query.to,
                    actor_id: query.actor_id,
                    action: query.action,
                    entity: query.entity,
                    entity_id: query.entity_id,
                    request_id: query.request_id,
                },
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(ChangeRecordListResponse {
        data: response
            .data
            .iter()
            .map(|record| {
                let name = record
                    .actor_id()
                    .and_then(|id| response.actor_names.get(&id).cloned());
                ChangeRecordData::new(record, name)
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/change-records/{id}",
    tag = "audit",
    params(("id" = Uuid, Path, description = "Id do registro de alteração")),
    responses(
        (status = 200, description = "O registro de alteração", body = ChangeRecordResponse),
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
) -> Result<ApiJson<ChangeRecordResponse>, UseCaseError> {
    let response = usecases
        .get_change_record
        .handle(&actor, GetChangeRecordRequest { id })
        .await?;
    Ok(ApiJson(ChangeRecordResponse {
        data: ChangeRecordData::new(&response.data, response.actor_name),
    }))
}
