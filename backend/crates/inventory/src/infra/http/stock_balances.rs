use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as InventoryState;
use super::enums;
use crate::application::usecases::stock_balance::list::ListStockBalancesRequest;
use crate::enterprise::entities::StockBalance;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListStockBalancesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    product_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(value_type = Option<enums::ProductCategory>)]
    category: Option<String>,
    subcategory: Option<String>,
    own_stock: Option<bool>,
    include_hidden: Option<bool>,
    negative: Option<bool>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct StockBalanceData {
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    value: i64,
    average_cost: Option<i64>,
}

impl From<&StockBalance> for StockBalanceData {
    fn from(balance: &StockBalance) -> Self {
        Self {
            product_id: balance.product_id,
            owner_id: balance.owner_id,
            harvest_id: balance.harvest_id,
            quantity: balance.quantity,
            value: balance.value,
            average_cost: balance.average_cost(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct StockBalanceListResponse {
    data: Vec<StockBalanceData>,
    meta: PageMeta,
}

#[utoipa::path(
    get,
    path = "/stock-balances",
    tag = "inventory",
    params(ListStockBalancesQuery),
    responses(
        (status = 200, description = "Os saldos da empresa ativa; `average_cost` em centavos por kg, L ou unidade, só para exibir", body = StockBalanceListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida ou `own_stock` com `owner_id`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListStockBalancesQuery>,
) -> Result<ApiJson<StockBalanceListResponse>, UseCaseError> {
    let response = usecases
        .list_stock_balances
        .handle(
            &actor,
            ListStockBalancesRequest {
                product_id: query.product_id,
                owner_id: query.owner_id,
                harvest_id: query.harvest_id,
                category: query.category,
                subcategory: query.subcategory,
                own_stock: query.own_stock.unwrap_or(false),
                include_hidden: query.include_hidden.unwrap_or(false),
                negative: query.negative.unwrap_or(false),
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(StockBalanceListResponse {
        data: response.data.iter().map(StockBalanceData::from).collect(),
        meta: response.meta,
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_list_documents_include_hidden_as_an_optional_boolean() {
        let params = serde_json::to_value(ListStockBalancesQuery::into_params(|| None)).unwrap();
        let include_hidden = params
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == json!("include_hidden"))
            .unwrap();

        assert!(include_hidden["schema"].to_string().contains("boolean"));
        assert_eq!(include_hidden["required"], json!(false));
    }

    #[test]
    fn the_list_documents_negative_as_an_optional_boolean() {
        let params = serde_json::to_value(ListStockBalancesQuery::into_params(|| None)).unwrap();
        let negative = params
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == json!("negative"))
            .unwrap();

        assert!(negative["schema"].to_string().contains("boolean"));
        assert_eq!(negative["required"], json!(false));
    }
}
