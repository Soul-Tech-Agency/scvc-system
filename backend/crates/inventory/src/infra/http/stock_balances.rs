use axum::extract::State;
use axum::http::HeaderName;
use axum::http::header::CACHE_CONTROL;
use chrono::{DateTime, FixedOffset, NaiveDate};
use chrono_tz::America::Sao_Paulo;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as InventoryState;
use super::enums;
use crate::application::repositories::GrainStock;
use crate::application::usecases::stock_balance::list::ListStockBalancesRequest;
use crate::application::usecases::stock_balance::summary::{StockSummary, SummarizeStockRequest};
use crate::application::usecases::stock_balance::totals::{
    ProductStockTotals, TotalStockBalancesRequest,
};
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

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct TotalStockBalancesQuery {
    #[param(required = true)]
    product_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    own_stock: Option<bool>,
    include_hidden: Option<bool>,
    negative: Option<bool>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct StockBalanceTotalsData {
    product_id: Uuid,
    quantity: i64,
    value: i64,
    count: i64,
}

impl From<&ProductStockTotals> for StockBalanceTotalsData {
    fn from(totals: &ProductStockTotals) -> Self {
        Self {
            product_id: totals.product_id,
            quantity: totals.totals.quantity,
            value: totals.totals.value,
            count: totals.totals.count,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct StockBalanceTotalsResponse {
    data: StockBalanceTotalsData,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct GrainStockData {
    product_id: Uuid,
    product_name: String,
    total: i64,
    own: i64,
    partners: i64,
    partners_owing: i64,
}

impl From<&GrainStock> for GrainStockData {
    fn from(stock: &GrainStock) -> Self {
        Self {
            product_id: stock.product_id,
            product_name: stock.product_name.clone(),
            total: stock.total,
            own: stock.own,
            partners: stock.partners,
            partners_owing: stock.partners_owing,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct StockSummaryData {
    date: NaiveDate,
    #[schema(value_type = String, format = DateTime)]
    as_of: DateTime<FixedOffset>,
    products: Vec<GrainStockData>,
}

impl From<&StockSummary> for StockSummaryData {
    fn from(summary: &StockSummary) -> Self {
        Self {
            date: summary.date,
            as_of: summary.as_of.with_timezone(&Sao_Paulo).fixed_offset(),
            products: summary.products.iter().map(GrainStockData::from).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct StockSummaryResponse {
    data: StockSummaryData,
}

type NoStore = [(HeaderName, &'static str); 1];

const NO_STORE: NoStore = [(CACHE_CONTROL, "no-store")];

#[utoipa::path(
    get,
    path = "/stock-balances/summary",
    tag = "inventory",
    responses(
        (status = 200, description = "Para cada produto da categoria Grãos não excluído, em gramas: o total, o estoque próprio, o dos parceiros e o dos parceiros com saldo negativo (`partners_owing`, 0 ou menos); produtos sem saldo vêm com zeros", body = StockSummaryResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn summary(
    State(usecases): InventoryState,
    actor: Actor,
) -> Result<(NoStore, ApiJson<StockSummaryResponse>), UseCaseError> {
    let response = usecases
        .summarize_stock
        .handle(&actor, SummarizeStockRequest)
        .await?;
    Ok((
        NO_STORE,
        ApiJson(StockSummaryResponse {
            data: StockSummaryData::from(&response.data),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/stock-balances/totals",
    tag = "inventory",
    params(TotalStockBalancesQuery),
    responses(
        (status = 200, description = "A soma dos saldos que a lista retornaria com os mesmos filtros, de um produto: `quantity` na menor unidade do produto, `value` em centavos e `count` (o `meta.total` da lista)", body = StockBalanceTotalsResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "`product_id` ausente ou `own_stock` com `owner_id`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn totals(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<TotalStockBalancesQuery>,
) -> Result<ApiJson<StockBalanceTotalsResponse>, UseCaseError> {
    let response = usecases
        .total_stock_balances
        .handle(
            &actor,
            TotalStockBalancesRequest {
                product_id: query.product_id,
                owner_id: query.owner_id,
                harvest_id: query.harvest_id,
                own_stock: query.own_stock.unwrap_or(false),
                include_hidden: query.include_hidden.unwrap_or(false),
                negative: query.negative.unwrap_or(false),
            },
        )
        .await?;
    Ok(ApiJson(StockBalanceTotalsResponse {
        data: StockBalanceTotalsData::from(&response.data),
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
