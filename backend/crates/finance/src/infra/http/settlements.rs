use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as FinanceState;
use super::schemas;
use crate::application::usecases::settlement::get::GetSettlementRequest;
use crate::application::usecases::settlement::list::ListSettlementsRequest;
use crate::application::usecases::settlement::register::RegisterSettlementRequest;
use crate::application::usecases::settlement::remove::RemoveSettlementRequest;
use crate::enterprise::entities::Settlement;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterSettlementBody {
    title_id: Uuid,
    installment_number: i16,
    account_id: Uuid,
    amount: i64,
    #[serde(default)]
    interest: i64,
    #[serde(default)]
    discount: i64,
    settled_on: NaiveDate,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListSettlementsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    title_id: Option<Uuid>,
    account_id: Option<Uuid>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SettlementData {
    id: Uuid,
    title_id: Uuid,
    #[schema(value_type = schemas::CashDirection)]
    direction: String,
    installment_number: i16,
    account_id: Uuid,
    amount: i64,
    interest: i64,
    discount: i64,
    total: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Settlement> for SettlementData {
    fn from(settlement: &Settlement) -> Self {
        Self {
            id: settlement.id(),
            title_id: settlement.title_id(),
            direction: settlement.direction().as_str().to_string(),
            installment_number: settlement.installment_number(),
            account_id: settlement.account_id(),
            amount: settlement.amount(),
            interest: settlement.interest(),
            discount: settlement.discount(),
            total: settlement.total(),
            settled_on: settlement.settled_on(),
            created_at: settlement.created_at(),
            deleted_at: settlement.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SettlementResponse {
    data: SettlementData,
}

impl SettlementResponse {
    fn of(settlement: &Settlement) -> ApiJson<Self> {
        ApiJson(Self {
            data: settlement.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SettlementListResponse {
    data: Vec<SettlementData>,
    meta: PageMeta,
}

#[utoipa::path(
    post, path = "/settlements", tag = "finance",
    request_body = RegisterSettlementBody,
    responses(
        (status = 201, description = "Baixa registrada", body = SettlementResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Título ou conta não encontrado", body = ErrorBody),
        (status = 409, description = "O título mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `settlement_exceeds_installment`, `settlement_total_not_positive` ou `transaction_before_opening`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterSettlementBody>,
) -> Result<(StatusCode, ApiJson<SettlementResponse>), UseCaseError> {
    let response = usecases
        .register_settlement
        .handle(
            &actor,
            RegisterSettlementRequest {
                title_id: body.title_id,
                installment_number: body.installment_number,
                account_id: body.account_id,
                amount: body.amount,
                interest: body.interest,
                discount: body.discount,
                settled_on: body.settled_on,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, SettlementResponse::of(&response.data)))
}

#[utoipa::path(
    get, path = "/settlements", tag = "finance",
    params(ListSettlementsQuery),
    responses(
        (status = 200, description = "As baixas, da mais recente", body = SettlementListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListSettlementsQuery>,
) -> Result<ApiJson<SettlementListResponse>, UseCaseError> {
    let response = usecases
        .list_settlements
        .handle(
            &actor,
            ListSettlementsRequest {
                title_id: query.title_id,
                account_id: query.account_id,
                from: query.from,
                to: query.to,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(SettlementListResponse {
        data: response.data.iter().map(SettlementData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/settlements/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da baixa")),
    responses(
        (status = 200, description = "A baixa", body = SettlementResponse),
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
) -> Result<ApiJson<SettlementResponse>, UseCaseError> {
    let response = usecases
        .get_settlement
        .handle(&actor, GetSettlementRequest { id })
        .await?;
    Ok(SettlementResponse::of(&response.data))
}

#[utoipa::path(
    delete, path = "/settlements/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da baixa")),
    responses(
        (status = 200, description = "Baixa estornada, com o seu lançamento", body = SettlementResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 409, description = "O título mudou nesse meio-tempo", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<SettlementResponse>, UseCaseError> {
    let response = usecases
        .remove_settlement
        .handle(&actor, RemoveSettlementRequest { id })
        .await?;
    Ok(SettlementResponse::of(&response.data))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use serde_json::json;

    use super::*;
    use crate::enterprise::value_objects::CashDirection;

    #[test]
    fn the_direction_is_on_the_wire() {
        let settlement = |direction| {
            Settlement::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                direction,
                1,
                Uuid::now_v7(),
                100,
                0,
                0,
                Utc::now().date_naive(),
                Utc::now(),
            )
            .unwrap()
        };

        let received = serde_json::to_value(SettlementData::from(&settlement(CashDirection::In)));
        let paid = serde_json::to_value(SettlementData::from(&settlement(CashDirection::Out)));

        assert_eq!(received.unwrap()["direction"], json!("in"));
        assert_eq!(paid.unwrap()["direction"], json!("out"));
    }
}
