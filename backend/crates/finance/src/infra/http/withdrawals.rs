use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as FinanceState;
use super::schemas;
use crate::application::usecases::withdrawal::cancel::CancelWithdrawalRequest;
use crate::application::usecases::withdrawal::get::GetWithdrawalRequest;
use crate::application::usecases::withdrawal::list::ListWithdrawalsRequest;
use crate::application::usecases::withdrawal::update::UpdateWithdrawalRequest;
use crate::enterprise::entities::Withdrawal;

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateWithdrawalBody {
    fee_per_sack: i64,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListWithdrawalsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    producer_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(value_type = Option<schemas::CommercialStatus>)]
    status: Option<String>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct WithdrawalData {
    id: Uuid,
    movement_id: Uuid,
    ticket_id: Option<Uuid>,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    withdrawn_on: NaiveDate,
    harvest_id: Option<Uuid>,
    fee_per_sack: Option<i64>,
    value: Option<i64>,
    #[schema(value_type = schemas::CommercialStatus)]
    status: String,
    created_at: DateTime<Utc>,
}

impl From<&Withdrawal> for WithdrawalData {
    fn from(withdrawal: &Withdrawal) -> Self {
        Self {
            id: withdrawal.id(),
            movement_id: withdrawal.movement_id(),
            ticket_id: withdrawal.ticket_id(),
            producer_id: withdrawal.producer_id(),
            product_id: withdrawal.product_id(),
            quantity: withdrawal.quantity(),
            withdrawn_on: withdrawal.withdrawn_on(),
            harvest_id: withdrawal.harvest_id(),
            fee_per_sack: withdrawal.charge().map(|c| c.fee_per_sack()),
            value: withdrawal.value(),
            status: withdrawal.status().as_str().to_string(),
            created_at: withdrawal.created_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct WithdrawalResponse {
    data: WithdrawalData,
}

impl WithdrawalResponse {
    fn of(withdrawal: &Withdrawal) -> ApiJson<Self> {
        ApiJson(Self {
            data: withdrawal.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct WithdrawalListResponse {
    data: Vec<WithdrawalData>,
    meta: PageMeta,
}

#[utoipa::path(
    get, path = "/withdrawals", tag = "finance",
    params(ListWithdrawalsQuery),
    responses(
        (status = 200, description = "As retiradas, da mais recente", body = WithdrawalListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Filtro ou paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListWithdrawalsQuery>,
) -> Result<ApiJson<WithdrawalListResponse>, UseCaseError> {
    let response = usecases
        .list_withdrawals
        .handle(
            &actor,
            ListWithdrawalsRequest {
                producer_id: query.producer_id,
                product_id: query.product_id,
                harvest_id: query.harvest_id,
                status: query.status,
                from: query.from,
                to: query.to,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(WithdrawalListResponse {
        data: response.data.iter().map(WithdrawalData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/withdrawals/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da retirada")),
    responses(
        (status = 200, description = "A retirada", body = WithdrawalResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<WithdrawalResponse>, UseCaseError> {
    let response = usecases
        .get_withdrawal
        .handle(&actor, GetWithdrawalRequest { id })
        .await?;
    Ok(WithdrawalResponse::of(&response.data))
}

#[utoipa::path(
    patch, path = "/withdrawals/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da retirada")),
    request_body = UpdateWithdrawalBody,
    responses(
        (status = 200, description = "Taxa definida; o título a receber acompanha", body = WithdrawalResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 409, description = "A retirada mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `title_has_settlements` ou `withdrawal_not_open`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateWithdrawalBody>,
) -> Result<ApiJson<WithdrawalResponse>, UseCaseError> {
    let response = usecases
        .update_withdrawal
        .handle(
            &actor,
            UpdateWithdrawalRequest {
                id,
                fee_per_sack: body.fee_per_sack,
            },
        )
        .await?;
    Ok(WithdrawalResponse::of(&response.data))
}

#[utoipa::path(
    post, path = "/withdrawals/{id}/cancel", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da retirada")),
    responses(
        (status = 200, description = "Retirada cancelada, sem o seu título a receber", body = WithdrawalResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 409, description = "A retirada mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "`title_has_settlements` ou `withdrawal_not_open`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn cancel(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<WithdrawalResponse>, UseCaseError> {
    let response = usecases
        .cancel_withdrawal
        .handle(&actor, CancelWithdrawalRequest { id })
        .await?;
    Ok(WithdrawalResponse::of(&response.data))
}
