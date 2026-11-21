use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{State as FinanceState, nullable, schemas};
use crate::application::usecases::sale::cancel::CancelSaleRequest;
use crate::application::usecases::sale::get::GetSaleRequest;
use crate::application::usecases::sale::list::ListSalesRequest;
use crate::application::usecases::sale::update::UpdateSaleRequest;
use crate::enterprise::entities::Sale;

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateSaleBody {
    #[serde(default, deserialize_with = "nullable")]
    #[schema(nullable)]
    buyer_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "nullable")]
    #[schema(nullable)]
    price_per_sack: Option<Option<i64>>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListSalesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    buyer_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(value_type = Option<schemas::CommercialStatus>)]
    status: Option<String>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SaleItemData {
    quantity: i64,
    price_per_sack: Option<i64>,
    fixation_id: Option<Uuid>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SaleData {
    id: Uuid,
    movement_id: Uuid,
    ticket_id: Option<Uuid>,
    buyer_id: Option<Uuid>,
    product_id: Uuid,
    quantity: i64,
    sold_on: NaiveDate,
    #[schema(value_type = schemas::SaleSource)]
    source: String,
    occurred_at: DateTime<Utc>,
    harvest_id: Option<Uuid>,
    price_per_sack: Option<i64>,
    contract_id: Option<Uuid>,
    items: Vec<SaleItemData>,
    value: Option<i64>,
    #[schema(value_type = schemas::CommercialStatus)]
    status: String,
    created_at: DateTime<Utc>,
}

impl From<&Sale> for SaleData {
    fn from(sale: &Sale) -> Self {
        Self {
            id: sale.id(),
            movement_id: sale.movement_id(),
            ticket_id: sale.ticket_id(),
            buyer_id: sale.buyer_id(),
            product_id: sale.product_id(),
            quantity: sale.quantity(),
            sold_on: sale.sold_on(),
            source: sale.source().as_str().to_string(),
            occurred_at: sale.occurred_at(),
            harvest_id: sale.harvest_id(),
            price_per_sack: sale.price_per_sack(),
            contract_id: sale.contract_id(),
            items: sale
                .items()
                .iter()
                .map(|i| SaleItemData {
                    quantity: i.quantity,
                    price_per_sack: i.price_per_sack,
                    fixation_id: i.fixation_id,
                    board_price_id: i.board_price_id,
                    value: i.value,
                })
                .collect(),
            value: sale.value(),
            status: sale.status().as_str().to_string(),
            created_at: sale.created_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SaleResponse {
    data: SaleData,
}

impl SaleResponse {
    fn of(sale: &Sale) -> ApiJson<Self> {
        ApiJson(Self { data: sale.into() })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SaleListResponse {
    data: Vec<SaleData>,
    meta: PageMeta,
}

#[utoipa::path(
    get, path = "/sales", tag = "finance",
    params(ListSalesQuery),
    responses(
        (status = 200, description = "As vendas, da mais recente", body = SaleListResponse),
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
    ApiQuery(query): ApiQuery<ListSalesQuery>,
) -> Result<ApiJson<SaleListResponse>, UseCaseError> {
    let response = usecases
        .list_sales
        .handle(
            &actor,
            ListSalesRequest {
                buyer_id: query.buyer_id,
                product_id: query.product_id,
                harvest_id: query.harvest_id,
                status: query.status,
                from: query.from,
                to: query.to,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(SaleListResponse {
        data: response.data.iter().map(SaleData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/sales/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da venda")),
    responses(
        (status = 200, description = "A venda", body = SaleResponse),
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
) -> Result<ApiJson<SaleResponse>, UseCaseError> {
    let response = usecases
        .get_sale
        .handle(&actor, GetSaleRequest { id })
        .await?;
    Ok(SaleResponse::of(&response.data))
}

#[utoipa::path(
    patch, path = "/sales/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da venda")),
    request_body = UpdateSaleBody,
    responses(
        (status = 200, description = "Venda alterada; com comprador e preço, gera o título a receber", body = SaleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Venda ou comprador não encontrado", body = ErrorBody),
        (status = 409, description = "A venda mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "Dados inválidos ou `sale_not_pending`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateSaleBody>,
) -> Result<ApiJson<SaleResponse>, UseCaseError> {
    let response = usecases
        .update_sale
        .handle(
            &actor,
            UpdateSaleRequest {
                id,
                buyer_id: body.buyer_id,
                price_per_sack: body.price_per_sack,
            },
        )
        .await?;
    Ok(SaleResponse::of(&response.data))
}

#[utoipa::path(
    post, path = "/sales/{id}/cancel", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da venda")),
    responses(
        (status = 200, description = "Venda cancelada", body = SaleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 409, description = "A venda mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "`sale_not_pending`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn cancel(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<SaleResponse>, UseCaseError> {
    let response = usecases
        .cancel_sale
        .handle(&actor, CancelSaleRequest { id })
        .await?;
    Ok(SaleResponse::of(&response.data))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::enterprise::entities::sale::tests::sale;
    use crate::enterprise::value_objects::SaleSource;

    #[test]
    fn the_source_and_the_moment_are_on_the_wire() {
        let to_producer = sale(Uuid::now_v7(), SaleSource::Transfer, None);
        let exit = sale(Uuid::now_v7(), SaleSource::Exit, None);

        let transfer_body = serde_json::to_value(SaleData::from(&to_producer)).unwrap();
        let exit_body = serde_json::to_value(SaleData::from(&exit)).unwrap();

        assert_eq!(transfer_body["source"], json!("transfer"));
        assert_eq!(exit_body["source"], json!("exit"));
        assert_eq!(
            transfer_body["occurred_at"],
            json!(to_producer.occurred_at())
        );
        assert_eq!(transfer_body["status"], json!("pending"));
    }
}
