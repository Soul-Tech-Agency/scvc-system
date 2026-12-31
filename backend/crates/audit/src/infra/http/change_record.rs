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
use crate::application::usecases::change_record::get::GetChangeRecordRequest;
use crate::application::usecases::change_record::list::ListChangeRecordsRequest;
use crate::enterprise::entities::change_record::ChangeRecord;

#[derive(Debug, Serialize, ToSchema)]
pub struct ChangeRecordData {
    id: Uuid,
    #[schema(required = true)]
    request_id: Option<Uuid>,
    actor_kind: ActorKindData,
    #[schema(required = true)]
    actor_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    actor_name: Option<String>,
    #[schema(example = "party.partner.update")]
    action: String,
    #[schema(example = "partner")]
    entity: String,
    entity_id: Uuid,
    #[schema(required = true, value_type = Option<Object>)]
    before: Option<serde_json::Value>,
    #[schema(required = true, value_type = Option<Object>)]
    after: Option<serde_json::Value>,
    #[schema(required = true)]
    assistant_connection_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    #[schema(required = true)]
    anonymized_at: Option<DateTime<Utc>>,
}

impl From<&Named<ChangeRecord>> for ChangeRecordData {
    fn from(named: &Named<ChangeRecord>) -> Self {
        let record = &named.record;
        Self {
            id: record.id(),
            request_id: record.request_id(),
            actor_kind: record.actor_kind().into(),
            actor_id: record.actor_id(),
            actor_name: named.actor_name.clone(),
            action: record.action().to_string(),
            entity: record.entity().to_string(),
            entity_id: record.entity_id(),
            before: record.before().cloned(),
            after: record.after().cloned(),
            assistant_connection_id: record.assistant_connection_id(),
            occurred_at: record.occurred_at(),
            anonymized_at: record.anonymized_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChangeRecordBody {
    data: ChangeRecordData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChangeRecordListBody {
    data: Vec<ChangeRecordData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ChangeRecordListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "2026-10-01T00:00:00-03:00")]
    from: Option<DateTime<Utc>>,
    #[param(example = "2026-10-31T23:59:59-03:00")]
    to: Option<DateTime<Utc>>,
    actor_id: Option<Uuid>,
    #[param(example = "party.partner.update")]
    action: Option<String>,
    #[param(example = "partner")]
    entity: Option<String>,
    entity_id: Option<Uuid>,
    request_id: Option<Uuid>,
    assistant_connection_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/change-records",
    operation_id = "audit_change_record_list",
    tag = "audit",
    security(("session" = []), ("integration_key" = [])),
    params(
        ChangeRecordListQuery,
    ),
    responses(
        (status = 200, description = "The company's change records, newest first. `from` and `to` are ISO 8601 times with an offset (`+` encoded as `%2B`), both included and both optional; the text filters match the whole value. A personal value the caller may not see (a partner's payment account without `partner_payment_account:read`) is `\"[restricted]\"` in `before` and `after`. A movement's ids (product, owner, harvest) and balance of another company are `\"[restricted]\"` for every reader. The grain merchant's ticket on a harvest record, and the reason, the recipient and who answered of a company withdrawal, are `\"[restricted]\"` for an integration key and the assistant. For a reader of the bills who may not see each person's pay (no `salary:read`), every value of a record of pay is `\"[restricted]\"`", body = ChangeRecordListBody),
        (status = 400, description = "Malformed query, such as a time without its offset (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `change_record:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, period (`to` before `from`), or filter (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): AuditState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ChangeRecordListQuery>,
) -> Result<Json<ChangeRecordListBody>, UseCaseError> {
    let response = usecases
        .list_change_records
        .handle(
            &actor,
            ListChangeRecordsRequest {
                page: query.page,
                per_page: query.per_page,
                from: query.from,
                to: query.to,
                actor_id: query.actor_id,
                action: query.action,
                entity: query.entity,
                entity_id: query.entity_id,
                request_id: query.request_id,
                assistant_connection_id: query.assistant_connection_id,
            },
        )
        .await?;

    Ok(Json(ChangeRecordListBody {
        data: response.data.iter().map(ChangeRecordData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/change-records/{id}",
    operation_id = "audit_change_record_get",
    tag = "audit",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The change record's id"),
    ),
    responses(
        (status = 200, description = "The change record. When it needs a permission the caller lacks to show its personal values (a partner's payment account without `partner_payment_account:read`), each of them, in `before` and `after`, is `\"[restricted]\"`. A movement's ids (product, owner, harvest) and balance of another company (a transfer between companies) are `\"[restricted]\"` for every reader. The grain merchant's ticket on a harvest record, and the reason, the recipient and who answered of a company withdrawal, are `\"[restricted]\"` for an integration key and the assistant. For a reader of the bills who may not see each person's pay (no `salary:read`), every value of a record of pay is `\"[restricted]\"`", body = ChangeRecordBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `change_record:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such record in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): AuditState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ChangeRecordBody>, UseCaseError> {
    let response = usecases
        .get_change_record
        .handle(&actor, GetChangeRecordRequest { id })
        .await?;

    Ok(Json(ChangeRecordBody {
        data: ChangeRecordData::from(&response.data),
    }))
}
