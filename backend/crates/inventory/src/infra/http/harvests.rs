use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as InventoryState;
use super::enums;
use crate::application::usecases::harvest::costs::{HarvestCosts, HarvestCostsRequest};
use crate::application::usecases::harvest::get::GetHarvestRequest;
use crate::application::usecases::harvest::list::ListHarvestsRequest;
use crate::application::usecases::harvest::purge::PurgeHarvestRequest;
use crate::application::usecases::harvest::register::RegisterHarvestRequest;
use crate::application::usecases::harvest::remove::RemoveHarvestRequest;
use crate::application::usecases::harvest::update::UpdateHarvestRequest;
use crate::enterprise::entities::Harvest;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterHarvestBody {
    name: String,
    #[schema(value_type = enums::Crop)]
    crop: String,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateHarvestBody {
    name: Option<String>,
    starts_on: Option<NaiveDate>,
    ends_on: Option<NaiveDate>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListHarvestsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    #[param(value_type = Option<enums::Crop>)]
    crop: Option<String>,
    date: Option<NaiveDate>,
    #[param(example = "0195f2a0-0000-7000-8000-000000000001,0195f2a0-0000-7000-8000-000000000002")]
    ids: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct HarvestData {
    id: Uuid,
    name: String,
    crop: enums::Crop,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Harvest> for HarvestData {
    fn from(harvest: &Harvest) -> Self {
        Self {
            id: harvest.id(),
            name: harvest.name().to_string(),
            crop: harvest.crop().into(),
            starts_on: harvest.starts_on(),
            ends_on: harvest.ends_on(),
            created_at: harvest.created_at(),
            deleted_at: harvest.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct HarvestResponse {
    data: HarvestData,
}

impl HarvestResponse {
    fn of(harvest: &Harvest) -> ApiJson<Self> {
        ApiJson(Self {
            data: harvest.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct HarvestListResponse {
    data: Vec<HarvestData>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct HarvestCostItemData {
    product_id: Uuid,
    quantity: i64,
    cost: i64,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct HarvestCostsData {
    items: Vec<HarvestCostItemData>,
    total: i64,
}

impl From<HarvestCosts> for HarvestCostsData {
    fn from(costs: HarvestCosts) -> Self {
        Self {
            items: costs
                .items
                .into_iter()
                .map(|item| HarvestCostItemData {
                    product_id: item.product_id,
                    quantity: item.quantity,
                    cost: item.cost,
                })
                .collect(),
            total: costs.total,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct HarvestCostsResponse {
    data: HarvestCostsData,
}

#[utoipa::path(
    post,
    path = "/harvests",
    tag = "inventory",
    request_body = RegisterHarvestBody,
    responses(
        (status = 201, description = "Safra cadastrada", body = HarvestResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `name_in_use` ou `harvest_overlap`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): InventoryState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterHarvestBody>,
) -> Result<(StatusCode, ApiJson<HarvestResponse>), UseCaseError> {
    let response = usecases
        .register_harvest
        .handle(
            &actor,
            RegisterHarvestRequest {
                name: body.name,
                crop: body.crop,
                starts_on: body.starts_on,
                ends_on: body.ends_on,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, HarvestResponse::of(&response.data)))
}

#[utoipa::path(
    get,
    path = "/harvests",
    tag = "inventory",
    params(ListHarvestsQuery),
    responses(
        (status = 200, description = "As safras da empresa ativa", body = HarvestListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação ou cultura inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListHarvestsQuery>,
) -> Result<ApiJson<HarvestListResponse>, UseCaseError> {
    let response = usecases
        .list_harvests
        .handle(
            &actor,
            ListHarvestsRequest {
                crop: query.crop,
                date: query.date,
                ids: query.ids,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(HarvestListResponse {
        data: response.data.iter().map(HarvestData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/harvests/{id}",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id da safra")),
    responses(
        (status = 200, description = "A safra", body = HarvestResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<HarvestResponse>, UseCaseError> {
    let response = usecases
        .get_harvest
        .handle(&actor, GetHarvestRequest { id })
        .await?;
    Ok(HarvestResponse::of(&response.data))
}

#[utoipa::path(
    patch,
    path = "/harvests/{id}",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id da safra")),
    request_body = UpdateHarvestBody,
    responses(
        (status = 200, description = "Safra alterada", body = HarvestResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `name_in_use` ou `harvest_overlap`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateHarvestBody>,
) -> Result<ApiJson<HarvestResponse>, UseCaseError> {
    let response = usecases
        .update_harvest
        .handle(
            &actor,
            UpdateHarvestRequest {
                id,
                name: body.name,
                starts_on: body.starts_on,
                ends_on: body.ends_on,
            },
        )
        .await?;
    Ok(HarvestResponse::of(&response.data))
}

#[utoipa::path(
    delete,
    path = "/harvests/{id}",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id da safra")),
    responses(
        (status = 200, description = "Safra removida", body = HarvestResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 422, description = "`harvest_has_stock`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<HarvestResponse>, UseCaseError> {
    let response = usecases
        .remove_harvest
        .handle(&actor, RemoveHarvestRequest { id })
        .await?;
    Ok(HarvestResponse::of(&response.data))
}

#[utoipa::path(
    post,
    path = "/harvests/{id}/purge",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id da safra")),
    responses(
        (status = 200, description = "Safra apagada", body = HarvestResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 422, description = "`harvest_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn purge(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<HarvestResponse>, UseCaseError> {
    let response = usecases
        .purge_harvest
        .handle(&actor, PurgeHarvestRequest { id })
        .await?;
    Ok(HarvestResponse::of(&response.data))
}

#[utoipa::path(
    get,
    path = "/harvests/{id}/costs",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id da safra")),
    responses(
        (status = 200, description = "O que a safra gastou de cada produto", body = HarvestCostsResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn costs(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<HarvestCostsResponse>, UseCaseError> {
    let response = usecases
        .harvest_costs
        .handle(&actor, HarvestCostsRequest { id })
        .await?;
    Ok(ApiJson(HarvestCostsResponse {
        data: response.data.into(),
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::enterprise::entities::harvest::tests::soybean_2025;

    #[test]
    fn the_list_documents_ids_and_a_removed_harvest_carries_deleted_at() {
        let params = serde_json::to_value(ListHarvestsQuery::into_params(|| None)).unwrap();
        let mut removed = soybean_2025(Uuid::now_v7());
        removed.remove(Utc::now());

        let wire = serde_json::to_value(HarvestData::from(&removed)).unwrap();

        assert!(
            params
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["name"] == json!("ids") && p["required"] == json!(false))
        );
        assert_eq!(wire["deleted_at"], json!(removed.deleted_at()));
    }
}
