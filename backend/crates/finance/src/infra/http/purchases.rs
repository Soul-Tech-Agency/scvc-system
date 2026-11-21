use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::titles::{InstallmentBody, installments};
use super::{State as FinanceState, nullable, schemas};
use crate::application::usecases::purchase::SpotFields;
use crate::application::usecases::purchase::get::GetPurchaseRequest;
use crate::application::usecases::purchase::list::ListPurchasesRequest;
use crate::application::usecases::purchase::register::RegisterPurchaseRequest;
use crate::application::usecases::purchase::update::UpdatePurchaseRequest;
use crate::enterprise::entities::Purchase;

#[derive(Deserialize, ToSchema)]
pub(crate) struct SpotPriceBody {
    board_price_id: Option<Uuid>,
    #[serde(default)]
    premium: i64,
}

impl From<SpotPriceBody> for SpotFields {
    fn from(body: SpotPriceBody) -> Self {
        Self {
            board_price_id: body.board_price_id,
            premium: body.premium,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterPurchaseBody {
    producer_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    quantity: i64,
    purchased_on: NaiveDate,
    spot_price: Option<SpotPriceBody>,
    installments: Option<Vec<InstallmentBody>>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdatePurchaseBody {
    #[serde(default, deserialize_with = "nullable")]
    #[schema(nullable)]
    spot_price: Option<Option<SpotPriceBody>>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListPurchasesQuery {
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
pub(crate) struct SpotPriceData {
    board_price_id: Uuid,
    board_price: i64,
    premium: i64,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct PurchaseItemData {
    quantity: i64,
    price_per_sack: Option<i64>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct PurchaseData {
    id: Uuid,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    purchased_on: NaiveDate,
    harvest_id: Option<Uuid>,
    spot_price: Option<SpotPriceData>,
    contract_id: Option<Uuid>,
    items: Vec<PurchaseItemData>,
    value: Option<i64>,
    #[schema(value_type = schemas::CommercialStatus)]
    status: String,
    rejection_code: Option<String>,
    created_at: DateTime<Utc>,
}

impl From<&Purchase> for PurchaseData {
    fn from(purchase: &Purchase) -> Self {
        Self {
            id: purchase.id(),
            producer_id: purchase.producer_id(),
            product_id: purchase.product_id(),
            quantity: purchase.quantity(),
            purchased_on: purchase.purchased_on(),
            harvest_id: purchase.harvest_id(),
            spot_price: purchase.spot_price().map(|s| SpotPriceData {
                board_price_id: s.board_price_id(),
                board_price: s.board_price(),
                premium: s.premium(),
            }),
            contract_id: purchase.contract_id(),
            items: purchase
                .items()
                .iter()
                .map(|i| PurchaseItemData {
                    quantity: i.quantity,
                    price_per_sack: i.price_per_sack,
                    board_price_id: i.board_price_id,
                    value: i.value,
                })
                .collect(),
            value: purchase.value(),
            status: purchase.status().as_str().to_string(),
            rejection_code: purchase.rejection_code().map(str::to_string),
            created_at: purchase.created_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct PurchaseResponse {
    data: PurchaseData,
}

impl PurchaseResponse {
    fn of(purchase: &Purchase) -> ApiJson<Self> {
        ApiJson(Self {
            data: purchase.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct PurchaseListResponse {
    data: Vec<PurchaseData>,
    meta: PageMeta,
}

#[utoipa::path(
    post, path = "/purchases", tag = "finance",
    request_body = RegisterPurchaseBody,
    responses(
        (status = 201, description = "Compra registrada; o estoque move o grão", body = PurchaseResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Produtor, produto, safra ou lousa não encontrado", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `product_not_grain`, `harvest_crop_mismatch`, `insufficient_stock`, `board_price_missing`, `board_price_not_in_effect` ou `installments_total_mismatch`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterPurchaseBody>,
) -> Result<(StatusCode, ApiJson<PurchaseResponse>), UseCaseError> {
    let response = usecases
        .register_purchase
        .handle(
            &actor,
            RegisterPurchaseRequest {
                producer_id: body.producer_id,
                product_id: body.product_id,
                harvest_id: body.harvest_id,
                quantity: body.quantity,
                purchased_on: body.purchased_on,
                spot_price: body.spot_price.map(Into::into),
                installments: body.installments.map(installments),
            },
        )
        .await?;
    Ok((StatusCode::CREATED, PurchaseResponse::of(&response.data)))
}

#[utoipa::path(
    get, path = "/purchases", tag = "finance",
    params(ListPurchasesQuery),
    responses(
        (status = 200, description = "As compras, da mais recente", body = PurchaseListResponse),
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
    ApiQuery(query): ApiQuery<ListPurchasesQuery>,
) -> Result<ApiJson<PurchaseListResponse>, UseCaseError> {
    let response = usecases
        .list_purchases
        .handle(
            &actor,
            ListPurchasesRequest {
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
    Ok(ApiJson(PurchaseListResponse {
        data: response.data.iter().map(PurchaseData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/purchases/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da compra")),
    responses(
        (status = 200, description = "A compra", body = PurchaseResponse),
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
) -> Result<ApiJson<PurchaseResponse>, UseCaseError> {
    let response = usecases
        .get_purchase
        .handle(&actor, GetPurchaseRequest { id })
        .await?;
    Ok(PurchaseResponse::of(&response.data))
}

#[utoipa::path(
    patch, path = "/purchases/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da compra")),
    request_body = UpdatePurchaseBody,
    responses(
        (status = 200, description = "Preço da compra definido ou retirado", body = PurchaseResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Compra ou lousa não encontrada", body = ErrorBody),
        (status = 409, description = "A compra mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `purchase_not_pending`, `board_price_missing` ou `board_price_not_in_effect`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePurchaseBody>,
) -> Result<ApiJson<PurchaseResponse>, UseCaseError> {
    let response = usecases
        .update_purchase
        .handle(
            &actor,
            UpdatePurchaseRequest {
                id,
                spot_price: body.spot_price.flatten().map(Into::into),
            },
        )
        .await?;
    Ok(PurchaseResponse::of(&response.data))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::enterprise::entities::purchase::tests::purchase;

    #[test]
    fn the_rejection_code_is_null_until_a_rejection_cancels_it() {
        let mut bought = purchase(Uuid::now_v7(), 1_000);
        let before = serde_json::to_value(PurchaseData::from(&bought)).unwrap();
        bought.reject(false, "insufficient_stock");
        let after = serde_json::to_value(PurchaseData::from(&bought)).unwrap();

        assert_eq!(before["rejection_code"], json!(null));
        assert_eq!(after["rejection_code"], json!("insufficient_stock"));
        assert_eq!(after["status"], json!("canceled"));
    }
}
