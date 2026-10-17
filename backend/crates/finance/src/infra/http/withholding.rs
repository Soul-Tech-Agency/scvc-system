use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::repositories::traits::purchase_withholding_repository::{
    WithheldEntry, WithheldTotal,
};
use crate::application::repositories::traits::withholding_tax_repository::ProducerTax;
use crate::application::usecases::Labels;
use crate::application::usecases::producer_withholding::get::{
    GetProducerWithholdingsRequest, GetProducerWithholdingsUseCase,
};
use crate::application::usecases::producer_withholding::update::{
    ProducerWithholdingInput, UpdateProducerWithholdingsRequest, UpdateProducerWithholdingsUseCase,
};
use crate::application::usecases::purchase_withholding::list::{
    ListPurchaseWithholdingsRequest, ListPurchaseWithholdingsUseCase,
};
use crate::application::usecases::withholding_tax::get::{
    GetWithholdingTaxRequest, GetWithholdingTaxUseCase,
};
use crate::application::usecases::withholding_tax::list::{
    ListWithholdingTaxesRequest, ListWithholdingTaxesUseCase,
};
use crate::application::usecases::withholding_tax::register::{
    RegisterWithholdingTaxRequest, RegisterWithholdingTaxUseCase,
};
use crate::application::usecases::withholding_tax::remove::{
    RemoveWithholdingTaxRequest, RemoveWithholdingTaxUseCase,
};
use crate::application::usecases::withholding_tax::update::{
    UpdateWithholdingTaxRequest, UpdateWithholdingTaxUseCase,
};
use crate::enterprise::entities::withholding_tax::WithholdingTax;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterWithholdingTaxBody {
    #[schema(example = "Funrural")]
    name: String,
    #[schema(example = "1.63")]
    rate: String,
    withheld_by_default: bool,
    active: bool,
    payee_id: Uuid,
    #[schema(minimum = 1, maximum = 31, example = 20)]
    due_day: i16,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateWithholdingTaxBody {
    name: Option<String>,
    #[schema(example = "1.50")]
    rate: Option<String>,
    withheld_by_default: Option<bool>,
    active: Option<bool>,
    payee_id: Option<Uuid>,
    #[schema(minimum = 1, maximum = 31)]
    due_day: Option<i16>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingTaxData {
    id: Uuid,
    #[schema(example = "Funrural")]
    name: String,
    #[schema(example = "1.63")]
    rate: String,
    withheld_by_default: bool,
    active: bool,
    payee_id: Uuid,
    #[schema(required = true, example = "Receita Federal")]
    payee_name: Option<String>,
    #[schema(example = 20)]
    due_day: i16,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl WithholdingTaxData {
    fn new(tax: &WithholdingTax, labels: Option<&Labels>) -> Self {
        Self {
            id: tax.id(),
            name: tax.name().to_string(),
            rate: tax.rate().as_decimal(),
            withheld_by_default: tax.withheld_by_default(),
            active: tax.is_active(),
            payee_id: tax.payee_id(),
            payee_name: labels
                .and_then(|labels| labels.partner(tax.payee_id()))
                .map(str::to_string),
            due_day: tax.due_day(),
            created_at: tax.created_at(),
            deleted_at: tax.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingTaxBody {
    data: WithholdingTaxData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingTaxListBody {
    data: Vec<WithholdingTaxData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WithholdingTaxListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    active: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProducerWithholdingTaxData {
    tax_id: Uuid,
    #[schema(example = "Funrural")]
    name: String,
    #[schema(example = "1.63")]
    rate: String,
    active: bool,
    withheld_by_default: bool,
    #[schema(required = true, example = false)]
    setting: Option<bool>,
    withheld: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProducerWithholdingsData {
    producer_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    producer_name: Option<String>,
    taxes: Vec<ProducerWithholdingTaxData>,
}

impl ProducerWithholdingsData {
    fn new(producer_id: Uuid, taxes: &[ProducerTax], labels: &Labels) -> Self {
        Self {
            producer_id,
            producer_name: labels.partner(producer_id).map(str::to_string),
            taxes: taxes
                .iter()
                .map(|producer_tax| ProducerWithholdingTaxData {
                    tax_id: producer_tax.tax.id(),
                    name: producer_tax.tax.name().to_string(),
                    rate: producer_tax.tax.rate().as_decimal(),
                    active: producer_tax.tax.is_active(),
                    withheld_by_default: producer_tax.tax.withheld_by_default(),
                    setting: producer_tax.setting,
                    withheld: producer_tax.tax.withheld_for(producer_tax.setting),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProducerWithholdingsBody {
    data: ProducerWithholdingsData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ProducerWithholdingSettingBody {
    tax_id: Uuid,
    #[serde(default)]
    #[schema(required = true, example = false)]
    withheld: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProducerWithholdingsBody {
    taxes: Vec<ProducerWithholdingSettingBody>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithheldAmountData {
    purchase_id: Uuid,
    purchased_on: NaiveDate,
    producer_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    producer_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(example = 3_000_000)]
    gross_value: i64,
    tax_id: Uuid,
    #[schema(example = "Funrural")]
    tax_name: String,
    #[schema(example = "1.63")]
    rate: String,
    #[schema(example = 48_900)]
    amount: i64,
    #[schema(example = "withheld")]
    status: String,
    #[schema(required = true)]
    title_id: Option<Uuid>,
    #[schema(required = true, example = "open")]
    title_status: Option<String>,
}

impl WithheldAmountData {
    fn new(entry: &WithheldEntry, labels: &Labels) -> Self {
        Self {
            purchase_id: entry.purchase_id,
            purchased_on: entry.purchased_on,
            producer_id: entry.producer_id,
            producer_name: labels.partner(entry.producer_id).map(str::to_string),
            product_id: entry.product_id,
            product_name: labels
                .product(entry.product_id)
                .map(|product| product.name.clone()),
            gross_value: entry.gross_value,
            tax_id: entry.tax_id,
            tax_name: entry.tax_name.clone(),
            rate: entry.rate.as_decimal(),
            amount: entry.amount,
            status: entry.status.as_str().to_string(),
            title_id: entry.title_id,
            title_status: entry.title_status.map(|status| status.as_str().to_string()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithheldTotalData {
    tax_id: Uuid,
    #[schema(example = "Funrural")]
    name: String,
    #[schema(example = 93_900)]
    amount: i64,
    #[schema(example = 0)]
    reverted: i64,
}

impl From<&WithheldTotal> for WithheldTotalData {
    fn from(total: &WithheldTotal) -> Self {
        Self {
            tax_id: total.tax_id,
            name: total.name.clone(),
            amount: total.amount,
            reverted: total.reverted,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithheldAmountListMeta {
    page: u32,
    per_page: u32,
    total: i64,
    totals: Vec<WithheldTotalData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithheldAmountListBody {
    data: Vec<WithheldAmountData>,
    meta: WithheldAmountListMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PurchaseWithholdingListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "2026-03-01")]
    from: NaiveDate,
    #[param(example = "2026-03-31")]
    to: NaiveDate,
    tax_id: Option<Uuid>,
    producer_id: Option<Uuid>,
    #[param(example = "reverted")]
    status: Option<String>,
}

#[utoipa::path(
    post,
    path = "/withholding-taxes",
    operation_id = "finance_withholding_tax_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterWithholdingTaxBody,
        description = "A tax the company withholds from its grain purchases: `rate` is a decimal string with up to 2 places, above 0 and up to 100 (`\"1.63\"`); `payee_id` is the partner it is paid to (e.g., the Receita Federal); `due_day` (1 to 31) is the day of the next month the month's payable is due"
    ),
    responses(
        (status = 201, description = "The tax", body = WithholdingTaxBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The payee doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another tax has this name (`withholding_tax_name_in_use`), or one was registered with it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: `name`, `rate`, or `due_day`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterWithholdingTaxBody>,
) -> Result<(StatusCode, Json<WithholdingTaxBody>), UseCaseError> {
    let response =
        RegisterWithholdingTaxUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterWithholdingTaxRequest {
                    name: body.name,
                    rate: body.rate,
                    withheld_by_default: body.withheld_by_default,
                    active: body.active,
                    payee_id: body.payee_id,
                    due_day: body.due_day,
                },
            )
            .await?;
    Ok((
        StatusCode::CREATED,
        Json(WithholdingTaxBody {
            data: WithholdingTaxData::new(&response.data, Some(&response.labels)),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/withholding-taxes",
    operation_id = "finance_withholding_tax_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(WithholdingTaxListQuery),
    responses(
        (status = 200, description = "The company's taxes not removed, by `name`, then `id`", body = WithholdingTaxListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<WithholdingTaxListQuery>,
) -> Result<Json<WithholdingTaxListBody>, UseCaseError> {
    let response =
        ListWithholdingTaxesUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListWithholdingTaxesRequest {
                    page: query.page,
                    per_page: query.per_page,
                    active: query.active,
                },
            )
            .await?;
    Ok(Json(WithholdingTaxListBody {
        data: response
            .data
            .iter()
            .map(|tax| WithholdingTaxData::new(tax, Some(&response.labels)))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/withholding-taxes/{id}",
    operation_id = "finance_withholding_tax_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The tax's id")),
    responses(
        (status = 200, description = "The tax", body = WithholdingTaxBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such tax in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<WithholdingTaxBody>, UseCaseError> {
    let response =
        GetWithholdingTaxUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, GetWithholdingTaxRequest { id })
            .await?;
    Ok(Json(WithholdingTaxBody {
        data: WithholdingTaxData::new(&response.data, Some(&response.labels)),
    }))
}

#[utoipa::path(
    patch,
    path = "/withholding-taxes/{id}",
    operation_id = "finance_withholding_tax_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The tax's id")),
    request_body(
        content = UpdateWithholdingTaxBody,
        description = "Only the fields that change; any other field answers 400. Purchases registered or updated, and months created, from then on take the new values; the purchases that already withheld it keep their copied name and rate"
    ),
    responses(
        (status = 200, description = "The tax", body = WithholdingTaxBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such tax in the company, it was removed, or the new payee doesn't exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another tax has this name (`withholding_tax_name_in_use`), or it changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: `name`, `rate`, or `due_day`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateWithholdingTaxBody>,
) -> Result<Json<WithholdingTaxBody>, UseCaseError> {
    let response =
        UpdateWithholdingTaxUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateWithholdingTaxRequest {
                    id,
                    name: body.name,
                    rate: body.rate,
                    withheld_by_default: body.withheld_by_default,
                    active: body.active,
                    payee_id: body.payee_id,
                    due_day: body.due_day,
                },
            )
            .await?;
    Ok(Json(WithholdingTaxBody {
        data: WithholdingTaxData::new(&response.data, Some(&response.labels)),
    }))
}

#[utoipa::path(
    delete,
    path = "/withholding-taxes/{id}",
    operation_id = "finance_withholding_tax_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The tax's id")),
    responses(
        (status = 200, description = "The tax, removed (with `payee_name` null), and the producers' settings for it", body = WithholdingTaxBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such tax in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A purchase withheld it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Some purchase withheld it: deactivate it instead (`withholding_tax_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<WithholdingTaxBody>, UseCaseError> {
    let response = RemoveWithholdingTaxUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveWithholdingTaxRequest { id })
        .await?;
    Ok(Json(WithholdingTaxBody {
        data: WithholdingTaxData::new(&response.data, None),
    }))
}

#[utoipa::path(
    get,
    path = "/producer-withholdings/{producer_id}",
    operation_id = "finance_producer_withholding_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("producer_id" = Uuid, Path, description = "The producer's id (a partner of the company)")),
    responses(
        (status = 200, description = "Each tax not removed, by name: the producer's `setting` (`true`, `false`, or `null` when he has none) and whether it is `withheld` for him (an active tax, by his setting or, without one, by `withheld_by_default`)", body = ProducerWithholdingsBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn producer_get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(producer_id): ApiPath<Uuid>,
) -> Result<Json<ProducerWithholdingsBody>, UseCaseError> {
    let response =
        GetProducerWithholdingsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, GetProducerWithholdingsRequest { producer_id })
            .await?;
    Ok(Json(ProducerWithholdingsBody {
        data: ProducerWithholdingsData::new(response.producer_id, &response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/producer-withholdings/{producer_id}",
    operation_id = "finance_producer_withholding_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("producer_id" = Uuid, Path, description = "The producer's id (a partner of the company)")),
    request_body(
        content = UpdateProducerWithholdingsBody,
        description = "The producer's setting for each tax given: `withheld` `true` or `false` (e.g., `false` for the Funrural of a producer who contributes on his payroll), or `null` to go back to the tax's default; the taxes left out keep theirs"
    ),
    responses(
        (status = 200, description = "Each tax not removed with the producer's setting, as `finance_producer_withholding_get`", body = ProducerWithholdingsBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner, or a tax not in the company or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A tax was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A tax given twice (`invalid`, with `field` `taxes`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn producer_update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(producer_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateProducerWithholdingsBody>,
) -> Result<Json<ProducerWithholdingsBody>, UseCaseError> {
    let response =
        UpdateProducerWithholdingsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateProducerWithholdingsRequest {
                    producer_id,
                    taxes: body
                        .taxes
                        .into_iter()
                        .map(|setting| ProducerWithholdingInput {
                            tax_id: setting.tax_id,
                            withheld: setting.withheld,
                        })
                        .collect(),
                },
            )
            .await?;
    Ok(Json(ProducerWithholdingsBody {
        data: ProducerWithholdingsData::new(response.producer_id, &response.data, &response.labels),
    }))
}

#[utoipa::path(
    get,
    path = "/purchase-withholdings",
    operation_id = "finance_purchase_withholding_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(PurchaseWithholdingListQuery),
    responses(
        (status = 200, description = "The amounts withheld (`withheld`) or reverted (`reverted`: its purchase was canceled after its month was paid with it) of the priced purchases with `purchased_on` in the period (both dates required), latest first (`purchased_on`, the purchase's `created_at`, then `id`), each with its month's payable (`title_id` and `title_status`, null while the month has none); canceled ones are left out. `meta.totals` has one line per tax over the whole filtered set: `amount` (withheld and reverted) and `reverted`", body = WithheldAmountListBody),
        (status = 400, description = "Malformed query or a missing date (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or period, or a `status` other than `withheld` or `reverted` (`invalid`, with `field`; the status's message is \"Situação inválida.\")", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purchase_list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PurchaseWithholdingListQuery>,
) -> Result<Json<WithheldAmountListBody>, UseCaseError> {
    let response =
        ListPurchaseWithholdingsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListPurchaseWithholdingsRequest {
                    page: query.page,
                    per_page: query.per_page,
                    from: query.from,
                    to: query.to,
                    tax_id: query.tax_id,
                    producer_id: query.producer_id,
                    status: query.status,
                },
            )
            .await?;
    Ok(Json(WithheldAmountListBody {
        data: response
            .data
            .iter()
            .map(|entry| WithheldAmountData::new(entry, &response.labels))
            .collect(),
        meta: WithheldAmountListMeta {
            page: response.meta.page,
            per_page: response.meta.per_page,
            total: response.meta.total,
            totals: response
                .totals
                .iter()
                .map(WithheldTotalData::from)
                .collect(),
        },
    }))
}
