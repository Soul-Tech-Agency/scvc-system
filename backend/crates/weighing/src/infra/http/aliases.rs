use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as WeighingState;
use crate::application::usecases::discount_alias::get::GetDiscountAliasRequest;
use crate::application::usecases::discount_alias::list::ListDiscountAliasesRequest;
use crate::application::usecases::participant_alias::get::GetParticipantAliasRequest;
use crate::application::usecases::participant_alias::list::ListParticipantAliasesRequest;
use crate::application::usecases::participant_alias::update::UpdateParticipantAliasRequest;
use crate::application::usecases::product_alias::get::GetProductAliasRequest;
use crate::application::usecases::product_alias::list::ListProductAliasesRequest;
use crate::application::usecases::product_alias::update::UpdateProductAliasRequest;
use crate::enterprise::entities::{DiscountAlias, ParticipantAlias, ProductAlias};
use shared_kernel::value_objects::PartnerType;

#[derive(Serialize, ToSchema)]
pub(crate) struct ParticipantAliasData {
    id: Uuid,
    scale_id: Uuid,
    partner_type: PartnerType,
    external_id: String,
    name: String,
    partner_id: Option<Uuid>,
    own_stock: bool,
    created_at: DateTime<Utc>,
}

impl From<&ParticipantAlias> for ParticipantAliasData {
    fn from(alias: &ParticipantAlias) -> Self {
        Self {
            id: alias.id(),
            scale_id: alias.scale_id(),
            partner_type: alias.partner_type(),
            external_id: alias.external_id().to_string(),
            name: alias.name().to_string(),
            partner_id: alias.partner_id(),
            own_stock: alias.own_stock(),
            created_at: alias.created_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ParticipantAliasResponse {
    data: ParticipantAliasData,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ParticipantAliasListResponse {
    data: Vec<ParticipantAliasData>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ProductAliasData {
    id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: String,
    product_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

impl From<&ProductAlias> for ProductAliasData {
    fn from(alias: &ProductAlias) -> Self {
        Self {
            id: alias.id(),
            scale_id: alias.scale_id(),
            external_id: alias.external_id().to_string(),
            name: alias.name().to_string(),
            product_id: alias.product_id(),
            created_at: alias.created_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ProductAliasResponse {
    data: ProductAliasData,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ProductAliasListResponse {
    data: Vec<ProductAliasData>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct DiscountAliasData {
    id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: String,
    created_at: DateTime<Utc>,
}

impl From<&DiscountAlias> for DiscountAliasData {
    fn from(alias: &DiscountAlias) -> Self {
        Self {
            id: alias.id(),
            scale_id: alias.scale_id(),
            external_id: alias.external_id().to_string(),
            name: alias.name().to_string(),
            created_at: alias.created_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct DiscountAliasResponse {
    data: DiscountAliasData,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct DiscountAliasListResponse {
    data: Vec<DiscountAliasData>,
    meta: PageMeta,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListParticipantAliasesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    scale_id: Option<Uuid>,
    #[param(value_type = Option<PartnerType>)]
    partner_type: Option<String>,
    linked: Option<bool>,
    partner_id: Option<Uuid>,
    search: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListProductAliasesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    scale_id: Option<Uuid>,
    linked: Option<bool>,
    product_id: Option<Uuid>,
    search: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListDiscountAliasesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    scale_id: Option<Uuid>,
    search: Option<String>,
}

fn double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateParticipantAliasBody {
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<Uuid>, nullable)]
    partner_id: Option<Option<Uuid>>,
    own_stock: Option<bool>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateProductAliasBody {
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<Uuid>, nullable)]
    product_id: Option<Option<Uuid>>,
}

#[utoipa::path(
    get,
    path = "/participant-aliases",
    tag = "weighing",
    params(ListParticipantAliasesQuery),
    responses(
        (status = 200, description = "Os participantes como cadastrados nas balanças", body = ParticipantAliasListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Módulo indisponível para a empresa", body = ErrorBody),
        (status = 422, description = "Paginação ou filtro inválido", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list_participants(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListParticipantAliasesQuery>,
) -> Result<ApiJson<ParticipantAliasListResponse>, UseCaseError> {
    let response = usecases
        .list_participant_aliases
        .handle(
            &actor,
            ListParticipantAliasesRequest {
                scale_id: query.scale_id,
                partner_type: query.partner_type,
                linked: query.linked,
                partner_id: query.partner_id,
                search: query.search,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(ParticipantAliasListResponse {
        data: response.data.iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/participant-aliases/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do participante na balança")),
    responses(
        (status = 200, description = "O participante na balança", body = ParticipantAliasResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get_participant(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<ParticipantAliasResponse>, UseCaseError> {
    let response = usecases
        .get_participant_alias
        .handle(&actor, GetParticipantAliasRequest { id })
        .await?;
    Ok(ApiJson(ParticipantAliasResponse {
        data: (&response.data).into(),
    }))
}

#[utoipa::path(
    patch,
    path = "/participant-aliases/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do participante na balança")),
    request_body = UpdateParticipantAliasBody,
    responses(
        (status = 200, description = "Vínculo alterado", body = ParticipantAliasResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Participante ou parceiro não encontrado", body = ErrorBody),
        (status = 422, description = "Dados inválidos", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update_participant(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateParticipantAliasBody>,
) -> Result<ApiJson<ParticipantAliasResponse>, UseCaseError> {
    let response = usecases
        .update_participant_alias
        .handle(
            &actor,
            UpdateParticipantAliasRequest {
                id,
                partner_id: body.partner_id,
                own_stock: body.own_stock,
            },
        )
        .await?;
    Ok(ApiJson(ParticipantAliasResponse {
        data: (&response.data).into(),
    }))
}

#[utoipa::path(
    get,
    path = "/product-aliases",
    tag = "weighing",
    params(ListProductAliasesQuery),
    responses(
        (status = 200, description = "Os produtos como cadastrados nas balanças", body = ProductAliasListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Módulo indisponível para a empresa", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list_products(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListProductAliasesQuery>,
) -> Result<ApiJson<ProductAliasListResponse>, UseCaseError> {
    let response = usecases
        .list_product_aliases
        .handle(
            &actor,
            ListProductAliasesRequest {
                scale_id: query.scale_id,
                linked: query.linked,
                product_id: query.product_id,
                search: query.search,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(ProductAliasListResponse {
        data: response.data.iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/product-aliases/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do produto na balança")),
    responses(
        (status = 200, description = "O produto na balança", body = ProductAliasResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get_product(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<ProductAliasResponse>, UseCaseError> {
    let response = usecases
        .get_product_alias
        .handle(&actor, GetProductAliasRequest { id })
        .await?;
    Ok(ApiJson(ProductAliasResponse {
        data: (&response.data).into(),
    }))
}

#[utoipa::path(
    patch,
    path = "/product-aliases/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do produto na balança")),
    request_body = UpdateProductAliasBody,
    responses(
        (status = 200, description = "Vínculo alterado", body = ProductAliasResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Produto na balança ou no estoque não encontrado", body = ErrorBody),
        (status = 422, description = "`product_not_in_kilograms`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update_product(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateProductAliasBody>,
) -> Result<ApiJson<ProductAliasResponse>, UseCaseError> {
    let response = usecases
        .update_product_alias
        .handle(
            &actor,
            UpdateProductAliasRequest {
                id,
                product_id: body.product_id,
            },
        )
        .await?;
    Ok(ApiJson(ProductAliasResponse {
        data: (&response.data).into(),
    }))
}

#[utoipa::path(
    get,
    path = "/discount-aliases",
    tag = "weighing",
    params(ListDiscountAliasesQuery),
    responses(
        (status = 200, description = "Os tipos de desconto como cadastrados nas balanças", body = DiscountAliasListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Módulo indisponível para a empresa", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list_discounts(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListDiscountAliasesQuery>,
) -> Result<ApiJson<DiscountAliasListResponse>, UseCaseError> {
    let response = usecases
        .list_discount_aliases
        .handle(
            &actor,
            ListDiscountAliasesRequest {
                scale_id: query.scale_id,
                search: query.search,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(DiscountAliasListResponse {
        data: response.data.iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/discount-aliases/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do desconto na balança")),
    responses(
        (status = 200, description = "O tipo de desconto na balança", body = DiscountAliasResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get_discount(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<DiscountAliasResponse>, UseCaseError> {
    let response = usecases
        .get_discount_alias
        .handle(&actor, GetDiscountAliasRequest { id })
        .await?;
    Ok(ApiJson(DiscountAliasResponse {
        data: (&response.data).into(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absent_field_differs_from_null() {
        let empty: UpdateParticipantAliasBody = serde_json::from_str("{}").unwrap();
        let null: UpdateParticipantAliasBody =
            serde_json::from_str(r#"{"partner_id": null, "own_stock": false}"#).unwrap();
        let product: UpdateProductAliasBody = serde_json::from_str("{}").unwrap();

        assert_eq!((empty.partner_id, empty.own_stock), (None, None));
        assert_eq!((null.partner_id, null.own_stock), (Some(None), Some(false)));
        assert_eq!(product.product_id, None);
    }
}
