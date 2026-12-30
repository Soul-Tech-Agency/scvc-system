use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, TitleSummaryData};
use super::service_contract::{TicketErrorBody, ticket_error};
use crate::application::usecases::service_statement::StatementView;
use crate::application::usecases::service_statement::get::{
    GetServiceStatementRequest, GetServiceStatementUseCase,
};
use crate::application::usecases::service_statement::list::{
    ListServiceStatementsRequest, ListServiceStatementsUseCase,
};
use crate::application::usecases::service_statement::preview::{
    PreviewServiceStatementRequest, PreviewServiceStatementUseCase,
};
use crate::application::usecases::service_statement::register::{
    RegisterServiceStatementRequest, RegisterServiceStatementUseCase,
};
use crate::application::usecases::service_statement::reverse::{
    ReverseServiceStatementRequest, ReverseServiceStatementUseCase,
};
use crate::enterprise::entities::service_statement::ServiceStatementItem;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewServiceStatementBody {
    service_contract_id: Uuid,
    /// 1 to 500 tickets; or a period (`from` and `until`), one of the two
    ticket_ids: Option<Vec<Uuid>>,
    from: Option<NaiveDate>,
    until: Option<NaiveDate>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterServiceStatementBody {
    service_contract_id: Uuid,
    /// The preview's `contract_version`
    contract_version: i64,
    ticket_ids: Vec<Uuid>,
    #[schema(example = "2026-11-30")]
    issued_on: NaiveDate,
    category_id: Uuid,
    /// The preview's total, in cents
    total: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementItemData {
    ticket_id: Uuid,
    #[schema(example = "T-0042")]
    scale_code: String,
    second_weighing_at: DateTime<Utc>,
    #[schema(example = "drying")]
    service_type: &'static str,
    #[schema(example = "per_sack_per_moisture_point")]
    pricing: &'static str,
    price: i64,
    #[schema(required = true, example = "14")]
    base_moisture: Option<String>,
    basis_weight_grams: i64,
    #[schema(required = true, example = "18.5")]
    measured_moisture: Option<String>,
    #[schema(required = true, example = "4.5")]
    moisture_points: Option<String>,
    value: i64,
}

impl StatementItemData {
    fn of(item: &ServiceStatementItem) -> Self {
        Self {
            ticket_id: item.ticket_id,
            scale_code: item.scale_code.clone(),
            second_weighing_at: item.second_weighing_at,
            service_type: item.service_type.as_str(),
            pricing: item.pricing.kind().as_str(),
            price: item.pricing.price(),
            base_moisture: item
                .pricing
                .base_moisture()
                .map(|value| value.normalize().to_string()),
            basis_weight_grams: item.basis_weight_grams,
            measured_moisture: item
                .measured_moisture
                .map(|value| value.normalize().to_string()),
            moisture_points: item
                .moisture_points
                .map(|value| value.normalize().to_string()),
            value: item.value,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementFlagData {
    ticket_id: Uuid,
    #[schema(example = "ticket_without_moisture")]
    code: &'static str,
    /// Only for a ticket linked to this contract; `null` for any other id
    #[schema(required = true)]
    scale_code: Option<String>,
    #[schema(required = true)]
    second_weighing_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementPreviewData {
    contract_version: i64,
    truncated: bool,
    items: Vec<StatementItemData>,
    flagged: Vec<StatementFlagData>,
    billable_ticket_ids: Vec<Uuid>,
    total: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementPreviewBody {
    data: StatementPreviewData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementData {
    id: Uuid,
    service_contract_id: Uuid,
    partner_id: Uuid,
    issued_on: NaiveDate,
    category_id: Uuid,
    total: i64,
    #[schema(example = "confirmed")]
    status: &'static str,
    #[schema(required = true)]
    reversed_at: Option<DateTime<Utc>>,
    #[serde(flatten)]
    title: TitleSummaryData,
    received_amount: i64,
    /// The part of `received_amount` settled by an encontro de contas
    #[schema(required = false)]
    received_by_encontro_amount: i64,
    items: Vec<StatementItemData>,
    created_at: DateTime<Utc>,
}

impl StatementData {
    fn of(view: &StatementView) -> Self {
        let statement = &view.statement;
        Self {
            id: statement.id(),
            service_contract_id: statement.service_contract_id(),
            partner_id: view.partner_id,
            issued_on: statement.issued_on(),
            category_id: statement.category_id(),
            total: statement.total(),
            status: statement.status().as_str(),
            reversed_at: statement.reversed_at(),
            title: TitleSummaryData::of(
                view.title.as_ref(),
                view.title_not_charged,
                0,
                view.title_encontro,
            ),
            received_amount: view.received_amount(),
            received_by_encontro_amount: view.title_encontro,
            items: statement
                .items()
                .iter()
                .map(StatementItemData::of)
                .collect(),
            created_at: statement.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementBody {
    data: StatementData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementListBody {
    data: Vec<StatementData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StatementListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    service_contract_id: Option<Uuid>,
    partner_id: Option<Uuid>,
    #[param(example = "confirmed")]
    status: Option<String>,
    from: Option<NaiveDate>,
    until: Option<NaiveDate>,
}

const STATEMENT_SHAPE: &str = "A statement (medição): the frozen bill of linked tickets, per ticket and line, with the ticket's scale code and weighing time copied at confirmation. Its receivable is summarized in the `title_*` fields (all `null` without one, with total 0 or once reversed) and `received_amount` (cents settled on it), shown without `title:read`";

#[utoipa::path(
    post,
    path = "/service-statements/preview",
    operation_id = "finance_service_statement_preview",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(content = PreviewServiceStatementBody, description = "The contract and either `ticket_ids` (1 to 500) or a period: the contract's linked unbilled tickets weighed in it (Brasília dates), at most 500 by weighing time"),
    responses(
        (status = 200, description = "The statement as confirm would compute it, writing nothing: `contract_version` to send back, the items, the refused tickets in `flagged` (`ticket_not_linkable`, `ticket_not_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous`), the billable ids, the total, and `truncated` when the period had more than 500 tickets", body = StatementPreviewBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_statement:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Both or neither of the tickets and the period, a period that ends before it starts, or 0 or more than 500 ids (`invalid`, with `field`); a closed contract (`service_contract_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<PreviewServiceStatementBody>,
) -> Result<Json<StatementPreviewBody>, UseCaseError> {
    let preview =
        PreviewServiceStatementUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                PreviewServiceStatementRequest {
                    service_contract_id: body.service_contract_id,
                    ticket_ids: body.ticket_ids,
                    from: body.from,
                    until: body.until,
                },
            )
            .await?
            .data;
    Ok(Json(StatementPreviewBody {
        data: StatementPreviewData {
            contract_version: preview.contract_version,
            truncated: preview.truncated,
            items: preview
                .computed
                .items
                .iter()
                .map(StatementItemData::of)
                .collect(),
            flagged: preview
                .computed
                .flags
                .iter()
                .map(|flag| StatementFlagData {
                    ticket_id: flag.ticket_id,
                    code: flag.refusal.code(),
                    scale_code: flag.scale_code.clone(),
                    second_weighing_at: flag.second_weighing_at,
                })
                .collect(),
            billable_ticket_ids: preview.computed.billable,
            total: preview.total,
        },
    }))
}

#[utoipa::path(
    post,
    path = "/service-statements",
    operation_id = "finance_service_statement_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(content = RegisterServiceStatementBody, description = "The preview's `contract_version`, billable `ticket_ids` (1 to 500) and `total`, the date (`issued_on`, not in the future), and an income category of the company"),
    responses(
        (status = 201, description = STATEMENT_SHAPE, body = StatementBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_statement:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract or category in the company, removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract, its links or its statements changed since the preview, or the total differs (`statement_changed`); nothing is billed", body = ErrorBody),
        (status = 422, description = "A refused ticket, with `error.ticket_id`: `ticket_not_linkable`, `ticket_not_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous`; a closed contract (`service_contract_closed`); an expense category (`category_kind_mismatch`); invalid data (`invalid`, with `field`)", body = TicketErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterServiceStatementBody>,
) -> Response {
    let result =
        RegisterServiceStatementUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterServiceStatementRequest {
                    service_contract_id: body.service_contract_id,
                    contract_version: body.contract_version,
                    ticket_ids: body.ticket_ids.clone(),
                    issued_on: body.issued_on,
                    category_id: body.category_id,
                    total: body.total,
                },
            )
            .await;
    match result {
        Ok(response) => (
            StatusCode::CREATED,
            Json(StatementBody {
                data: StatementData::of(&response.data),
            }),
        )
            .into_response(),
        Err(error) => ticket_error(error, &body.ticket_ids),
    }
}

#[utoipa::path(
    get,
    path = "/service-statements",
    operation_id = "finance_service_statement_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(StatementListQuery),
    responses(
        (status = 200, description = "The company's statements, latest first (`issued_on`, then `id`)", body = StatementListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_statement:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page or status (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<StatementListQuery>,
) -> Result<Json<StatementListBody>, UseCaseError> {
    let response =
        ListServiceStatementsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListServiceStatementsRequest {
                    page: query.page,
                    per_page: query.per_page,
                    service_contract_id: query.service_contract_id,
                    partner_id: query.partner_id,
                    status: query.status,
                    from: query.from,
                    until: query.until,
                },
            )
            .await?;
    Ok(Json(StatementListBody {
        data: response.data.iter().map(StatementData::of).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/service-statements/{id}",
    operation_id = "finance_service_statement_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The statement's id")),
    responses(
        (status = 200, description = STATEMENT_SHAPE, body = StatementBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_statement:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such statement in the company, or a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<StatementBody>, UseCaseError> {
    let response =
        GetServiceStatementUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, GetServiceStatementRequest { id })
            .await?;
    Ok(Json(StatementBody {
        data: StatementData::of(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/service-statements/{id}/reverse",
    operation_id = "finance_service_statement_reverse",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The statement's id")),
    responses(
        (status = 200, description = "The statement, reversed (kept): its receivable is removed and its tickets can be billed again; allowed on a closed contract", body = StatementBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_statement:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such statement in the company, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract or the receivable changed at the same time, such as a settlement (`conflict`)", body = ErrorBody),
        (status = 422, description = "Already reversed (`statement_reversed`, \"Esta medição já foi estornada.\"), or the receivable has a settlement (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reverse(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<StatementBody>, UseCaseError> {
    let response = ReverseServiceStatementUseCase::new(finance.repositories.clone())
        .handle(&actor, ReverseServiceStatementRequest { id })
        .await?;
    Ok(Json(StatementBody {
        data: StatementData::of(&response.data),
    }))
}
