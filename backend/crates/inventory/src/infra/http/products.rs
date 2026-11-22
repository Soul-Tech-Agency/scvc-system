use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as InventoryState;
use super::enums;
use crate::application::usecases::product::get::GetProductRequest;
use crate::application::usecases::product::list::ListProductsRequest;
use crate::application::usecases::product::purge::PurgeProductRequest;
use crate::application::usecases::product::register::RegisterProductRequest;
use crate::application::usecases::product::remove::RemoveProductRequest;
use crate::application::usecases::product::update::UpdateProductRequest;
use crate::enterprise::entities::Product;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterProductBody {
    name: String,
    #[schema(value_type = enums::ProductCategory)]
    category: String,
    subcategory: Option<String>,
    #[schema(value_type = enums::MeasurementUnit)]
    unit: String,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateProductBody {
    name: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListProductsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    #[param(value_type = Option<enums::ProductCategory>)]
    category: Option<String>,
    subcategory: Option<String>,
    search: Option<String>,
    #[param(example = "0195f2a0-0000-7000-8000-000000000001,0195f2a0-0000-7000-8000-000000000002")]
    ids: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ProductData {
    id: Uuid,
    name: String,
    category: enums::ProductCategory,
    subcategory: Option<String>,
    unit: enums::MeasurementUnit,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Product> for ProductData {
    fn from(product: &Product) -> Self {
        Self {
            id: product.id(),
            name: product.name().to_string(),
            category: (&product.category()).into(),
            subcategory: product.category().subcategory().map(str::to_string),
            unit: product.unit().into(),
            created_at: product.created_at(),
            deleted_at: product.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ProductResponse {
    data: ProductData,
}

impl ProductResponse {
    fn of(product: &Product) -> ApiJson<Self> {
        ApiJson(Self {
            data: product.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ProductListResponse {
    data: Vec<ProductData>,
    meta: PageMeta,
}

#[utoipa::path(
    post,
    path = "/products",
    tag = "inventory",
    request_body = RegisterProductBody,
    responses(
        (status = 201, description = "Produto cadastrado", body = ProductResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `name_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): InventoryState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterProductBody>,
) -> Result<(StatusCode, ApiJson<ProductResponse>), UseCaseError> {
    let response = usecases
        .register_product
        .handle(
            &actor,
            RegisterProductRequest {
                name: body.name,
                category: body.category,
                subcategory: body.subcategory,
                unit: body.unit,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, ProductResponse::of(&response.data)))
}

#[utoipa::path(
    get,
    path = "/products",
    tag = "inventory",
    params(ListProductsQuery),
    responses(
        (status = 200, description = "Os produtos da empresa ativa", body = ProductListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListProductsQuery>,
) -> Result<ApiJson<ProductListResponse>, UseCaseError> {
    let response = usecases
        .list_products
        .handle(
            &actor,
            ListProductsRequest {
                category: query.category,
                subcategory: query.subcategory,
                search: query.search,
                ids: query.ids,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(ProductListResponse {
        data: response.data.iter().map(ProductData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/products/{id}",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id do produto")),
    responses(
        (status = 200, description = "O produto", body = ProductResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<ProductResponse>, UseCaseError> {
    let response = usecases
        .get_product
        .handle(&actor, GetProductRequest { id })
        .await?;
    Ok(ProductResponse::of(&response.data))
}

#[utoipa::path(
    patch,
    path = "/products/{id}",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id do produto")),
    request_body = UpdateProductBody,
    responses(
        (status = 200, description = "Produto alterado", body = ProductResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `name_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateProductBody>,
) -> Result<ApiJson<ProductResponse>, UseCaseError> {
    let response = usecases
        .update_product
        .handle(
            &actor,
            UpdateProductRequest {
                id,
                name: body.name,
            },
        )
        .await?;
    Ok(ProductResponse::of(&response.data))
}

#[utoipa::path(
    delete,
    path = "/products/{id}",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id do produto")),
    responses(
        (status = 200, description = "Produto removido", body = ProductResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 422, description = "`product_has_stock`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<ProductResponse>, UseCaseError> {
    let response = usecases
        .remove_product
        .handle(&actor, RemoveProductRequest { id })
        .await?;
    Ok(ProductResponse::of(&response.data))
}

#[utoipa::path(
    post,
    path = "/products/{id}/purge",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id do produto")),
    responses(
        (status = 200, description = "Produto apagado", body = ProductResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 422, description = "`product_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn purge(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<ProductResponse>, UseCaseError> {
    let response = usecases
        .purge_product
        .handle(&actor, PurgeProductRequest { id })
        .await?;
    Ok(ProductResponse::of(&response.data))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::enterprise::entities::product::tests::diesel;

    #[test]
    fn the_list_documents_ids_and_a_removed_product_carries_deleted_at() {
        let params = serde_json::to_value(ListProductsQuery::into_params(|| None)).unwrap();
        let ids = params
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == json!("ids"))
            .unwrap();
        let mut removed = diesel(Uuid::now_v7());
        removed.remove(Utc::now());

        let wire = serde_json::to_value(ProductData::from(&removed)).unwrap();

        assert!(ids["schema"].to_string().contains("string"));
        assert_eq!(ids["required"], json!(false));
        assert_eq!(wire["deleted_at"], json!(removed.deleted_at()));
    }
}
