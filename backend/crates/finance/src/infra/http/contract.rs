use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, present};
use super::quality_standard::{QualityItemBody, QualityItemData, item_inputs};
use crate::application::usecases::Labels;
use crate::application::usecases::contract::close::{CloseContractRequest, CloseContractUseCase};
use crate::application::usecases::contract::figures::ContractView;
use crate::application::usecases::contract::get::{GetContractRequest, GetContractUseCase};
use crate::application::usecases::contract::list::{ListContractsRequest, ListContractsUseCase};
use crate::application::usecases::contract::next_number::{
    NextContractNumberRequest, NextContractNumberUseCase,
};
use crate::application::usecases::contract::register::{
    RegisterContractRequest, RegisterContractUseCase,
};
use crate::application::usecases::contract::remove::{
    RemoveContractRequest, RemoveContractUseCase,
};
use crate::application::usecases::contract::update::{
    UpdateContractRequest, UpdateContractUseCase,
};

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterContractBody {
    #[schema(example = "purchase")]
    kind: String,
    #[schema(example = "004/2026")]
    number: Option<String>,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    #[schema(example = 30_000_000)]
    quantity: i64,
    #[schema(example = "fixed")]
    pricing: String,
    #[schema(example = 6_000)]
    price_per_sack: Option<i64>,
    #[schema(example = 100)]
    premium: Option<i64>,
    #[schema(example = "term")]
    payment_modality: String,
    #[schema(example = 30)]
    payment_term_days: Option<i32>,
    payment_due_on: Option<NaiveDate>,
    #[schema(example = "2026-02-01")]
    delivery_from: NaiveDate,
    #[schema(example = "2026-04-30")]
    delivery_until: NaiveDate,
    notes: Option<String>,
    quality_items: Option<Vec<QualityItemBody>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateContractBody {
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "CT-7781")]
    number: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
    delivery_from: Option<NaiveDate>,
    delivery_until: Option<NaiveDate>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>)]
    payment_term_days: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>)]
    payment_due_on: Option<Option<NaiveDate>>,
    quantity: Option<i64>,
    pricing: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    price_per_sack: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    premium: Option<Option<i64>>,
    payment_modality: Option<String>,
    harvest_id: Option<Uuid>,
    quality_items: Option<Vec<QualityItemBody>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractData {
    id: Uuid,
    #[schema(example = "purchase")]
    kind: String,
    #[schema(required = true, example = "004/2026")]
    number: Option<String>,
    partner_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    partner_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    harvest_id: Uuid,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    quantity: i64,
    #[schema(example = "fixed")]
    pricing: String,
    #[schema(required = true)]
    price_per_sack: Option<i64>,
    #[schema(required = true)]
    premium: Option<i64>,
    #[schema(example = "term")]
    payment_modality: String,
    #[schema(required = true)]
    payment_term_days: Option<i32>,
    #[schema(required = true)]
    payment_due_on: Option<NaiveDate>,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    #[schema(required = true)]
    notes: Option<String>,
    #[schema(example = "open")]
    status: String,
    #[schema(required = true)]
    closed_at: Option<DateTime<Utc>>,
    delivered: i64,
    fixed: i64,
    covered: i64,
    uncovered: i64,
    #[schema(required = true)]
    effective_price: Option<i64>,
    #[schema(required = true)]
    unpriced_delivered: Option<i64>,
    #[schema(required = true)]
    average_linked_price: Option<i64>,
    #[schema(required = true)]
    margin_per_sack: Option<i64>,
    #[schema(required = true)]
    margin_total: Option<i64>,
    margin_partial: bool,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    quality_items: Vec<QualityItemData>,
}

impl ContractData {
    pub fn new(view: &ContractView, labels: &Labels) -> Self {
        let contract = &view.contract;
        let figures = &view.figures;
        Self {
            id: contract.id(),
            kind: contract.kind().as_str().to_string(),
            number: contract.number().map(|number| number.as_str().to_string()),
            partner_id: contract.partner_id(),
            partner_name: labels.partner(contract.partner_id()).map(str::to_string),
            product_id: contract.product_id(),
            product_name: labels
                .product(contract.product_id())
                .map(|product| product.name.clone()),
            harvest_id: contract.harvest_id(),
            harvest_name: labels.harvest(contract.harvest_id()).map(str::to_string),
            quantity: contract.quantity(),
            pricing: contract.pricing().as_str().to_string(),
            price_per_sack: contract.pricing().price_per_sack(),
            premium: contract.premium(),
            payment_modality: contract.payment().modality().as_str().to_string(),
            payment_term_days: contract.payment().term_days(),
            payment_due_on: contract.payment().due_on(),
            delivery_from: contract.delivery_from(),
            delivery_until: contract.delivery_until(),
            notes: contract.notes().map(str::to_string),
            status: if contract.closed_at().is_some() {
                "closed".to_string()
            } else {
                "open".to_string()
            },
            closed_at: contract.closed_at(),
            delivered: figures.delivered,
            fixed: figures.fixed,
            covered: figures.covered,
            uncovered: figures.uncovered,
            effective_price: figures.effective_price,
            unpriced_delivered: figures.unpriced_delivered,
            average_linked_price: figures.average_linked_price,
            margin_per_sack: figures.margin_per_sack,
            margin_total: figures.margin_total,
            margin_partial: figures.margin_partial,
            created_at: contract.created_at(),
            deleted_at: contract.deleted_at(),
            quality_items: QualityItemData::list(&view.quality_items),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractBody {
    data: ContractData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractListBody {
    data: Vec<ContractData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContractListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "sale")]
    kind: Option<String>,
    partner_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "on_fixation")]
    payment_modality: Option<String>,
    #[param(example = "open")]
    status: Option<String>,
    #[param(example = "004/2026")]
    number: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContractNextNumberQuery {
    #[param(example = "sale")]
    kind: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractNumberData {
    #[schema(example = "005/2026")]
    number: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractNumberBody {
    data: ContractNumberData,
}

const FIGURES: &str = "With its `quality_items` (a sale contract's classification standard, in order; empty for none) and its figures: `delivered` (the purchases or sales not canceled allocated to it), `fixed`, `covered`, `uncovered`, `effective_price` (the fixed price, or the average price of a purchase contract's purchases or of a sale contract's fixations; null while nothing is priced), `unpriced_delivered` (a sale contract a fixar: delivered grams waiting for a fixation), `average_linked_price`, and the gross margin (`margin_per_sack`, `margin_total`, null with nothing priced on a side; `margin_partial` while a side isn't priced for all of the linked quantity)";

#[utoipa::path(
    post,
    path = "/contracts",
    operation_id = "finance_contract_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterContractBody,
        description = "Without `number`, the contract gets the next number of its kind and year (`NNN/AAAA`, the year of the registration in Brasília time) when it is saved, so it may be a later one than `finance_contract_next_number` answered; with `number`, it keeps the typed one, trimmed. A sale contract without `quality_items` starts with a copy of its product's classification standard (none when the product has none); with them, it takes those (an empty list for none), in the shape of `finance_quality_standard_update`'s `items`. A purchase contract takes no `quality_items`"
    ),
    responses(
        (status = 201, description = "The contract, open, with its `number`", body = ContractBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The partner, the product, or the harvest doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another contract of the same kind, not removed, has the typed number, compared trimmed and without case (`contract_number_in_use`), or the next number was taken at the same time too often (`conflict`)", body = ErrorBody),
        (status = 422, description = "A product outside `Grain` (`product_not_grain`), a harvest of another crop (`harvest_crop_mismatch`), or invalid data (`invalid`, with `field`): no harvest, `on_fixation` with `fixed`, a `term` without exactly one of `payment_term_days` and `payment_due_on`, a `number` empty, past 30 characters, or with a control character, or `quality_items` on a purchase contract (\"Só contratos de venda têm padrão de classificação.\") or with an invalid item (as in `finance_quality_standard_update`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterContractBody>,
) -> Result<(StatusCode, Json<ContractBody>), UseCaseError> {
    let response =
        RegisterContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterContractRequest {
                    kind: body.kind,
                    number: body.number,
                    partner_id: body.partner_id,
                    product_id: body.product_id,
                    harvest_id: body.harvest_id,
                    quantity: body.quantity,
                    pricing: body.pricing,
                    price_per_sack: body.price_per_sack,
                    premium: body.premium,
                    payment_modality: body.payment_modality,
                    payment_term_days: body.payment_term_days,
                    payment_due_on: body.payment_due_on,
                    delivery_from: body.delivery_from,
                    delivery_until: body.delivery_until,
                    notes: body.notes,
                    quality_items: body.quality_items.map(item_inputs),
                },
            )
            .await?;
    Ok((
        StatusCode::CREATED,
        Json(ContractBody {
            data: ContractData::new(&response.data, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/contracts",
    operation_id = "finance_contract_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(ContractListQuery),
    responses(
        (status = 200, description = "The company's contracts not removed, latest first (`created_at`, then `id`); `status` is `open` or `closed`; `number` finds the contract with that whole number, compared trimmed and without case. Each one comes with its figures (see `finance_contract_get`)", body = ContractListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, kind, modality, or status (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ContractListQuery>,
) -> Result<Json<ContractListBody>, UseCaseError> {
    let response = ListContractsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListContractsRequest {
                page: query.page,
                per_page: query.per_page,
                kind: query.kind,
                partner_id: query.partner_id,
                product_id: query.product_id,
                harvest_id: query.harvest_id,
                payment_modality: query.payment_modality,
                status: query.status,
                number: query.number,
            },
        )
        .await?;
    Ok(Json(ContractListBody {
        data: response
            .data
            .iter()
            .map(|view| ContractData::new(view, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/contracts/next-number",
    operation_id = "finance_contract_next_number",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(ContractNextNumberQuery),
    responses(
        (status = 200, description = "The number a new contract of that kind would get now: the highest `NNN/AAAA` of the kind and the current year in Brasília time among the company's contracts, removed ones included, plus 1 (`001/AAAA` when there is none). The number saved may be a later one if another contract takes it first", body = ContractNumberBody),
        (status = 400, description = "Malformed query or no `kind` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:create` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A kind other than `purchase` or `sale` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn next_number(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ContractNextNumberQuery>,
) -> Result<Json<ContractNumberBody>, UseCaseError> {
    let response = NextContractNumberUseCase::new(finance.repositories.clone())
        .handle(&actor, NextContractNumberRequest { kind: query.kind })
        .await?;
    Ok(Json(ContractNumberBody {
        data: ContractNumberData {
            number: response.data.as_str().to_string(),
        },
    }))
}

#[utoipa::path(
    get,
    path = "/contracts/{id}",
    operation_id = "finance_contract_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    responses(
        (status = 200, description = FIGURES, body = ContractBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response = GetContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetContractRequest { id })
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/contracts/{id}",
    operation_id = "finance_contract_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    request_body(
        content = UpdateContractBody,
        description = "Only the fields that change; `null` clears `notes`, `payment_term_days`, `payment_due_on`, `price_per_sack`, or `premium`. The number changes any time, also on a closed contract, trimmed, and never back to `null` once the contract has one (`null` on a contract without a number changes nothing); a typed `NNN/AAAA` moves the sequence of its kind and year. The notes, the delivery period, and the payment term change any time (for purchases and sales from then on); the quantity, never below what is delivered, fixed, or linked; the pricing, the premium, the modality, and the harvest, only before any purchase, sale, or fixation (the harvest also only without links). A sale contract's `quality_items` replace its whole classification standard while it is open, whatever was delivered (an empty list removes it; the company's standard doesn't change), in the shape of `finance_quality_standard_update`'s `items`; a purchase contract takes none"
    ),
    responses(
        (status = 200, description = "The contract with the changes", body = ContractBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract or harvest in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another contract of the same kind, not removed, has the number, compared trimmed and without case (`contract_number_in_use`), or it was changed, or got an allocation, at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The terms after an allocation or fixation (`contract_in_use`), the harvest while linked (`contract_linked`), a quantity below what is used (`contract_quantity_below_used`), a harvest of another crop (`harvest_crop_mismatch`), other `quality_items` on a closed contract (`contract_closed`), or invalid data (`invalid`, with `field`): a `number` empty, `null` once the contract has one, past 30 characters, or with a control character, or `quality_items` on a purchase contract or with an invalid item", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateContractBody>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response = UpdateContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            UpdateContractRequest {
                id,
                number: body.number,
                notes: body.notes,
                delivery_from: body.delivery_from,
                delivery_until: body.delivery_until,
                payment_term_days: body.payment_term_days,
                payment_due_on: body.payment_due_on,
                quantity: body.quantity,
                pricing: body.pricing,
                price_per_sack: body.price_per_sack,
                premium: body.premium,
                payment_modality: body.payment_modality,
                harvest_id: body.harvest_id,
                quality_items: body.quality_items.map(item_inputs),
            },
        )
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/close",
    operation_id = "finance_contract_close",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    responses(
        (status = 200, description = "The contract, closed: it takes no new allocations, fixations, or links, and keeps its links as history. Closing a closed contract changes nothing", body = ContractBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn close(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response = CloseContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, CloseContractRequest { id })
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    delete,
    path = "/contracts/{id}",
    operation_id = "finance_contract_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    responses(
        (status = 200, description = "The contract, removed, with its links deleted", body = ContractBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "It has purchases, sales, or fixations (`contract_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response = RemoveContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, RemoveContractRequest { id })
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}
