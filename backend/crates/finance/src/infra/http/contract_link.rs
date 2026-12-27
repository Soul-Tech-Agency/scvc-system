use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::Labels;
use crate::application::usecases::contract::figures::ContractView;
use crate::application::usecases::contract_link::ContractLinkView;
use crate::application::usecases::contract_link::get::{
    GetContractLinkRequest, GetContractLinkUseCase,
};
use crate::application::usecases::contract_link::list::{
    ListContractLinksRequest, ListContractLinksUseCase,
};
use crate::application::usecases::contract_link::register::{
    RegisterContractLinkRequest, RegisterContractLinkUseCase,
};
use crate::application::usecases::contract_link::remove::{
    RemoveContractLinkRequest, RemoveContractLinkUseCase,
};
use crate::application::usecases::contract_link::update::{
    UpdateContractLinkRequest, UpdateContractLinkUseCase,
};
use crate::enterprise::entities::contract_link::ContractLink;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterContractLinkBody {
    sale_contract_id: Uuid,
    purchase_contract_id: Uuid,
    #[schema(example = 30_000_000)]
    quantity: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateContractLinkBody {
    quantity: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkedContractData {
    id: Uuid,
    #[schema(required = true, example = "004/2026")]
    number: Option<String>,
    partner_id: Uuid,
    #[schema(required = true)]
    partner_name: Option<String>,
    #[schema(required = true, value_type = i64)]
    quantity: Option<i64>,
    #[schema(example = "fixed")]
    pricing: String,
    #[schema(required = true)]
    price_per_sack: Option<i64>,
    #[schema(required = true)]
    effective_price: Option<i64>,
    covered: i64,
    #[schema(required = true, value_type = i64)]
    uncovered: Option<i64>,
    #[schema(example = "open")]
    status: String,
}

impl LinkedContractData {
    fn new(view: &ContractView, labels: &Labels) -> Self {
        let contract = &view.contract;
        Self {
            id: contract.id(),
            number: contract.number().map(|number| number.as_str().to_string()),
            partner_id: contract.partner_id(),
            partner_name: labels.partner(contract.partner_id()).map(str::to_string),
            quantity: contract.quantity(),
            pricing: contract.pricing().as_str().to_string(),
            price_per_sack: contract.pricing().price_per_sack(),
            effective_price: view.figures.effective_price,
            covered: view.figures.covered,
            uncovered: view.figures.uncovered,
            status: if contract.closed_at().is_some() {
                "closed".to_string()
            } else {
                "open".to_string()
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractLinkData {
    id: Uuid,
    sale_contract_id: Uuid,
    purchase_contract_id: Uuid,
    quantity: i64,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    harvest_id: Uuid,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    sale_contract: LinkedContractData,
    purchase_contract: LinkedContractData,
    created_at: DateTime<Utc>,
}

impl ContractLinkData {
    fn new(view: &ContractLinkView, labels: &Labels) -> Self {
        let sale = &view.sale.contract;
        Self {
            id: view.link.id(),
            sale_contract_id: view.link.sale_contract_id(),
            purchase_contract_id: view.link.purchase_contract_id(),
            quantity: view.link.quantity(),
            product_id: sale.product_id(),
            product_name: labels
                .product(sale.product_id())
                .map(|product| product.name.clone()),
            harvest_id: sale.harvest_id(),
            harvest_name: labels.harvest(sale.harvest_id()).map(str::to_string),
            sale_contract: LinkedContractData::new(&view.sale, labels),
            purchase_contract: LinkedContractData::new(&view.purchase, labels),
            created_at: view.link.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractLinkBody {
    data: ContractLinkData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractLinkListBody {
    data: Vec<ContractLinkData>,
    meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RemovedContractLinkData {
    id: Uuid,
    sale_contract_id: Uuid,
    purchase_contract_id: Uuid,
    quantity: i64,
    created_at: DateTime<Utc>,
}

impl From<&ContractLink> for RemovedContractLinkData {
    fn from(link: &ContractLink) -> Self {
        Self {
            id: link.id(),
            sale_contract_id: link.sale_contract_id(),
            purchase_contract_id: link.purchase_contract_id(),
            quantity: link.quantity(),
            created_at: link.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RemovedContractLinkBody {
    data: RemovedContractLinkData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContractLinkListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    sale_contract_id: Option<Uuid>,
    purchase_contract_id: Option<Uuid>,
}

#[utoipa::path(
    post,
    path = "/contract-links",
    operation_id = "finance_contract_link_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterContractLinkBody,
    responses(
        (status = 201, description = "The link, with both contracts' coverage and prices; it never moves stock or money, nor allocates purchases or sales, nor changes a title", body = ContractLinkBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract_link:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A contract doesn't exist in the company, or was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The two contracts are already linked (`contract_link_exists`), or a contract changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not an open sale and an open purchase contract of the same product and harvest (`contracts_not_linkable`), more than a contract has free (`link_exceeds_contract`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterContractLinkBody>,
) -> Result<(StatusCode, Json<ContractLinkBody>), UseCaseError> {
    let response =
        RegisterContractLinkUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterContractLinkRequest {
                    sale_contract_id: body.sale_contract_id,
                    purchase_contract_id: body.purchase_contract_id,
                    quantity: body.quantity,
                },
            )
            .await?;
    Ok((
        StatusCode::CREATED,
        Json(ContractLinkBody {
            data: ContractLinkData::new(&response.data, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/contract-links",
    operation_id = "finance_contract_link_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(ContractLinkListQuery),
    responses(
        (status = 200, description = "The company's links, latest first (`created_at`, then `id`)", body = ContractLinkListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract_link:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ContractLinkListQuery>,
) -> Result<Json<ContractLinkListBody>, UseCaseError> {
    let response =
        ListContractLinksUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListContractLinksRequest {
                    page: query.page,
                    per_page: query.per_page,
                    sale_contract_id: query.sale_contract_id,
                    purchase_contract_id: query.purchase_contract_id,
                },
            )
            .await?;
    Ok(Json(ContractLinkListBody {
        data: response
            .data
            .iter()
            .map(|view| ContractLinkData::new(view, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/contract-links/{id}",
    operation_id = "finance_contract_link_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The link's id")),
    responses(
        (status = 200, description = "The link", body = ContractLinkBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract_link:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such link in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ContractLinkBody>, UseCaseError> {
    let response = GetContractLinkUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetContractLinkRequest { id })
        .await?;
    Ok(Json(ContractLinkBody {
        data: ContractLinkData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/contract-links/{id}",
    operation_id = "finance_contract_link_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The link's id")),
    request_body(content = UpdateContractLinkBody, description = "Only the quantity changes, within what both contracts have free"),
    responses(
        (status = 200, description = "The link with the new quantity", body = ContractLinkBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract_link:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such link in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A contract changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "More than a contract has free (`link_exceeds_contract`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateContractLinkBody>,
) -> Result<Json<ContractLinkBody>, UseCaseError> {
    let response =
        UpdateContractLinkUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateContractLinkRequest {
                    id,
                    quantity: body.quantity,
                },
            )
            .await?;
    Ok(Json(ContractLinkBody {
        data: ContractLinkData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    delete,
    path = "/contract-links/{id}",
    operation_id = "finance_contract_link_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The link's id")),
    responses(
        (status = 200, description = "The link as it was before it was deleted", body = RemovedContractLinkBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract_link:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such link in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<RemovedContractLinkBody>, UseCaseError> {
    let response = RemoveContractLinkUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveContractLinkRequest { id })
        .await?;
    Ok(Json(RemovedContractLinkBody {
        data: RemovedContractLinkData::from(&response.data),
    }))
}
