use std::collections::HashMap;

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
use super::purchase::{CompetenceWarningData, ProducerNoteData};
use crate::application::repositories::traits::purchase_withholding_repository::{
    Guide, WaitingGuide, WaitingPurchase, WithheldEntry, WithheldTotal,
};
use crate::application::repositories::traits::withholding_tax_repository::ProducerTax;
use crate::application::usecases::Labels;
use crate::application::usecases::period_close::month_text;
use crate::application::usecases::producer_withholding::get::{
    GetProducerWithholdingsRequest, GetProducerWithholdingsUseCase,
};
use crate::application::usecases::producer_withholding::update::{
    ProducerWithholdingInput, UpdateProducerWithholdingsRequest, UpdateProducerWithholdingsUseCase,
};
use crate::application::usecases::purchase_withholding::guides::{
    ListGuidesRequest, ListGuidesUseCase,
};
use crate::application::usecases::purchase_withholding::guides_waiting::{
    ListGuidesWaitingRequest, ListGuidesWaitingUseCase,
};
use crate::application::usecases::purchase_withholding::list::{
    ListPurchaseWithholdingsRequest, ListPurchaseWithholdingsUseCase,
};
use crate::application::usecases::purchase_withholding::purchases_waiting::{
    ListPurchasesWaitingRequest, ListPurchasesWaitingUseCase,
};
use crate::application::usecases::withholding_competence::recompute::{
    RecomputeCompetenceRequest, RecomputeCompetenceUseCase, RecomputeMode, RecomputeResult,
    guide_notice,
};
use crate::application::usecases::withholding_tax::get::{
    GetWithholdingTaxRequest, GetWithholdingTaxUseCase,
};
use crate::application::usecases::withholding_tax::list::{
    ListWithholdingTaxesRequest, ListWithholdingTaxesUseCase,
};
use crate::application::usecases::withholding_tax::notices::ListWithholdingNoticesUseCase;
use crate::application::usecases::withholding_tax::register::{
    RegisterWithholdingTaxRequest, RegisterWithholdingTaxUseCase,
};
use crate::application::usecases::withholding_tax::remove::{
    RemoveWithholdingTaxRequest, RemoveWithholdingTaxUseCase,
};
use crate::application::usecases::withholding_tax::update::{
    UpdateWithholdingTaxRequest, UpdateWithholdingTaxUseCase,
};
use crate::enterprise::entities::withholding_notice::{WithholdingChange, WithholdingNotice};
use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::competence::NoteRef;
use crate::enterprise::value_objects::competence_plan::GuideAmounts;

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
    /// When the due day is not a business day (banking calendar, Monday to Friday): `previous_business_day` (the default) or `none`
    #[schema(example = "previous_business_day")]
    due_day_adjustment: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateWithholdingTaxBody {
    name: Option<String>,
    #[schema(example = "1.50")]
    rate: Option<String>,
    /// Why the rate changes, at least 10 characters. Required when it does.
    #[schema(example = "Nova lei do Funrural")]
    rate_reason: Option<String>,
    withheld_by_default: Option<bool>,
    /// Why the tax stops being withheld, at least 10 characters. Required to turn it off or `withheld_by_default` from `true` to `false`
    #[schema(example = "Lei nova dispensou a retenção")]
    withholding_reason: Option<String>,
    active: Option<bool>,
    payee_id: Option<Uuid>,
    #[schema(minimum = 1, maximum = 31)]
    due_day: Option<i16>,
    /// `previous_business_day` or `none`
    #[schema(example = "none")]
    due_day_adjustment: Option<String>,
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
    /// `previous_business_day` or `none`
    #[schema(example = "previous_business_day")]
    due_day_adjustment: String,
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
            due_day_adjustment: tax.due_day_adjustment().as_str().to_string(),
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
pub struct WithholdingTaxUpdateMeta {
    /// The tax's months whose due date this update recalculated (never settled, one installment)
    #[schema(example = 2)]
    months_recalculated: usize,
    /// The tax's months whose dates this update kept off the new rule: their payable ever had a
    /// settlement, or has several installments; a month already on the computed date counts in
    /// neither
    #[schema(example = 1)]
    months_kept: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingTaxUpdateBody {
    data: WithholdingTaxData,
    meta: WithholdingTaxUpdateMeta,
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
    /// Why the producer is left without a tax, at least 10 characters. Required when he is.
    #[schema(example = "Produtor paga na folha de pagamento")]
    withholding_reason: Option<String>,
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
    /// The payable's place among the month's, 1 the first
    #[schema(example = 1)]
    title_number: Option<i64>,
    /// The part of the payable that left its purchases after a payment
    #[schema(example = 0)]
    title_difference: Option<i64>,
    #[schema(example = "2026-10-01")]
    competence: NaiveDate,
    #[schema(example = "fiscal_invoice")]
    competence_source: String,
    #[schema(required = true, example = "2026-11-01")]
    competence_pending: Option<NaiveDate>,
    /// Why the move to `competence_pending` waits: `held_leaving_settled`,
    /// `held_entering_settled`, `emptying_settled_month`, `held_installments`,
    /// `held_period_closed`, or `awaiting_recompute`; null exactly when `competence_pending` is
    #[schema(required = true, example = "held_leaving_settled")]
    competence_pending_reason: Option<String>,
    /// The month's payable's own date: its earliest installment still open, or its last one when
    /// all are settled; null while the month has no payable
    #[schema(required = true, example = "2026-12-18")]
    due_on: Option<NaiveDate>,
}

impl WithheldAmountData {
    fn new(entry: &WithheldEntry, labels: &Labels) -> Self {
        let guide = entry.guide.as_ref();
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
            title_id: guide.map(|guide| guide.title_id),
            title_status: guide.map(|guide| guide.status().to_string()),
            title_number: guide.map(|guide| guide.number),
            title_difference: guide.map(|guide| guide.difference),
            competence: entry.competence,
            competence_source: entry.competence_source.as_str().to_string(),
            competence_pending: entry.competence_pending,
            competence_pending_reason: entry
                .competence_pending_reason
                .map(|reason| reason.as_str().to_string()),
            due_on: guide.map(|guide| guide.due_on),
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
    /// `competence` (the default: the purchases' competence month, as the DARF) or
    /// `purchased_on`.
    #[param(example = "competence")]
    period: Option<String>,
}

#[utoipa::path(
    post,
    path = "/withholding-taxes",
    operation_id = "finance_withholding_tax_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterWithholdingTaxBody,
        description = "A tax the company withholds from its grain purchases: `rate` is a decimal string with up to 2 places, above 0 and up to 100 (`\"1.63\"`); `payee_id` is the partner it is paid to (e.g., the Receita Federal); `due_day` (1 to 31) is the day of the next month the month's payable is due; `due_day_adjustment` (`previous_business_day` by default, or `none`) moves a due day without bank service to the previous business day, never into the competence month (then the next business day)"
    ),
    responses(
        (status = 201, description = "The tax", body = WithholdingTaxBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The payee doesn't exist in the company (`not_found`), or the company is a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another tax has this name (`withholding_tax_name_in_use`), or one was registered with it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: `name`, `rate`, `due_day`, or `due_day_adjustment`)", body = ErrorBody),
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
                    due_day_adjustment: body.due_day_adjustment,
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
        (status = 404, description = "The company is a farm (`not_found`)", body = ErrorBody),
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
        (status = 404, description = "No such tax in the company, or it was removed (`not_found`), or the company is a farm (`not_found`)", body = ErrorBody),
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
        description = "Only the fields that change; any other field answers 400. Purchases registered or updated, and months created, from then on take the new values; the purchases that already withheld it keep their copied name and rate. A new `due_day` or `due_day_adjustment` also recalculates, in the same transaction, the due date of the tax's existing months whose payable never had a settlement (reversed ones included) and has one installment, overwriting a date moved by hand; the others keep their dates. A new payee, due day, or adjustment tells the owners; a new `rate` needs `rate_reason`, and a tax turned off or no longer withheld by default needs `withholding_reason`; both tell them in the bell"
    ),
    responses(
        (status = 200, description = "The tax, and in `meta` how many of its months had their due date recalculated (`months_recalculated`) and how many kept dates off the new rule because their payable ever had a settlement or has several installments (`months_kept`); a month already on the computed date counts in neither", body = WithholdingTaxUpdateBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such tax in the company, it was removed, or the new payee doesn't exist (`not_found`), or the company is a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another tax has this name (`withholding_tax_name_in_use`), or it, one of its months' payables, or its months (one created at the same time) changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: `name`, `rate`, `rate_reason` when the rate changes without one, `withholding_reason` when the tax stops being withheld without one, `due_day`, or `due_day_adjustment`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateWithholdingTaxBody>,
) -> Result<Json<WithholdingTaxUpdateBody>, UseCaseError> {
    let response =
        UpdateWithholdingTaxUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateWithholdingTaxRequest {
                    id,
                    name: body.name,
                    rate: body.rate,
                    rate_reason: body.rate_reason,
                    withheld_by_default: body.withheld_by_default,
                    withholding_reason: body.withholding_reason,
                    active: body.active,
                    payee_id: body.payee_id,
                    due_day: body.due_day,
                    due_day_adjustment: body.due_day_adjustment,
                },
            )
            .await?;
    Ok(Json(WithholdingTaxUpdateBody {
        data: WithholdingTaxData::new(&response.data, Some(&response.labels)),
        meta: WithholdingTaxUpdateMeta {
            months_recalculated: response.months_recalculated,
            months_kept: response.months_kept,
        },
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingNoticeData {
    id: Uuid,
    /// `tax_removed`, `rate_changed`, `month_moved`, `tax_stopped` or `producer_stopped`
    #[schema(example = "month_moved")]
    kind: &'static str,
    /// Only in `tax_removed` and `month_moved`
    #[schema(required = true)]
    purchase_id: Option<Uuid>,
    /// Only in `producer_stopped`
    #[schema(required = true)]
    producer_id: Option<Uuid>,
    #[schema(required = true, example = "João da Silva")]
    producer_name: Option<String>,
    /// The tax, or the taxes separated by commas
    #[schema(example = "Funrural")]
    tax_name: String,
    /// Personal field; null in `month_moved`
    #[schema(required = true, example = "Produtor isento por liminar")]
    reason: Option<String>,
    /// Only in `rate_changed`
    #[schema(required = true, example = "1.50")]
    previous_rate: Option<String>,
    #[schema(required = true, example = "1.63")]
    rate: Option<String>,
    /// `yyyy-MM`, only in `month_moved`
    #[schema(required = true, example = "2026-09")]
    previous_month: Option<String>,
    #[schema(required = true, example = "2026-10")]
    month: Option<String>,
    /// Null when a key or the system made the change
    #[schema(required = true)]
    changed_by_name: Option<String>,
    occurred_at: DateTime<Utc>,
}

impl WithholdingNoticeData {
    fn new(notice: &WithholdingNotice, names: &HashMap<Uuid, String>, labels: &Labels) -> Self {
        let data = Self {
            id: notice.id,
            kind: notice.change.kind(),
            purchase_id: None,
            producer_id: None,
            producer_name: None,
            tax_name: notice.tax_name.clone(),
            reason: None,
            previous_rate: None,
            rate: None,
            previous_month: None,
            month: None,
            changed_by_name: notice.changed_by.and_then(|id| names.get(&id)).cloned(),
            occurred_at: notice.created_at,
        };
        match &notice.change {
            WithholdingChange::TaxRemoved {
                purchase_id,
                reason,
            } => Self {
                purchase_id: Some(*purchase_id),
                reason: Some(reason.as_str().to_string()),
                ..data
            },
            WithholdingChange::RateChanged {
                reason,
                previous,
                rate,
            } => Self {
                reason: Some(reason.as_str().to_string()),
                previous_rate: Some(previous.as_decimal()),
                rate: Some(rate.as_decimal()),
                ..data
            },
            WithholdingChange::MonthMoved {
                purchase_id,
                previous,
                month,
            } => Self {
                purchase_id: Some(*purchase_id),
                previous_month: Some(month_text(*previous)),
                month: Some(month_text(*month)),
                ..data
            },
            WithholdingChange::TaxStopped { reason } => Self {
                reason: Some(reason.as_str().to_string()),
                ..data
            },
            WithholdingChange::ProducerStopped {
                producer_id,
                reason,
            } => Self {
                producer_id: Some(*producer_id),
                producer_name: labels.partner(*producer_id).map(str::to_string),
                reason: Some(reason.as_str().to_string()),
                ..data
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingNoticesBody {
    /// Newest first
    data: Vec<WithholdingNoticeData>,
}

#[utoipa::path(
    get,
    path = "/withholding-notices",
    operation_id = "finance_withholding_notices",
    tag = "finance",
    security(("session" = [])),
    responses(
        (status = 200, description = "The changes of the last 7 days in what is withheld, at most the 100 newest: for an owner, the taxes taken off a purchase, the rates changed, and the taxes and producers no longer withheld, by somebody else, and the withholdings a note moved to another month; for any other member, only these. Not paged", body = WithholdingNoticesBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read`, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn notices(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<WithholdingNoticesBody>, UseCaseError> {
    let response =
        ListWithholdingNoticesUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor)
            .await?;
    Ok(Json(WithholdingNoticesBody {
        data: response
            .data
            .iter()
            .map(|notice| WithholdingNoticeData::new(notice, &response.names, &response.labels))
            .collect(),
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveWithholdingTaxBody {
    /// Trimmed, 10 to 5,000 characters
    #[schema(required = true, value_type = String, example = "Cadastrado em dobro")]
    reason: Option<String>,
}

#[utoipa::path(
    delete,
    path = "/withholding-taxes/{id}",
    operation_id = "finance_withholding_tax_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The tax's id")),
    request_body(content = Option<RemoveWithholdingTaxBody>, description = "Why it is removed, kept in the history; without it, 422 on `reason`"),
    responses(
        (status = 200, description = "The tax, removed (with `payee_name` null), and the producers' settings for it", body = WithholdingTaxBody),
        (status = 400, description = "Malformed id or body, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such tax in the company, or it was removed (`not_found`), or the company is a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A purchase withheld it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Some purchase withheld it: deactivate it instead (`withholding_tax_in_use`); or no reason, or one shorter than 10 characters (`invalid`, `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<RemoveWithholdingTaxBody>>,
) -> Result<Json<WithholdingTaxBody>, UseCaseError> {
    let reason = body.and_then(|ApiJson(body)| body.reason);
    let response = RemoveWithholdingTaxUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveWithholdingTaxRequest { id, reason })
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
        (status = 404, description = "No such partner in the company (`not_found`), or the company is a farm (`not_found`)", body = ErrorBody),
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
        description = "The producer's setting for each tax given: `withheld` `true` or `false` (e.g., `false` for the Funrural of a producer who contributes on his payroll), or `null` to go back to the tax's default; the taxes left out keep theirs. Leaving the producer without a tax needs `withholding_reason` and tells the owners in the bell; withholding it again needs none"
    ),
    responses(
        (status = 200, description = "Each tax not removed with the producer's setting, as `finance_producer_withholding_get`", body = ProducerWithholdingsBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withholding_tax:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner, or a tax not in the company or removed (`not_found`), or the company is a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A tax was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A tax given twice (`invalid`, with `field` `taxes`), or the producer left without a tax and no reason of at least 10 characters (`invalid`, with `field` `withholding_reason`)", body = ErrorBody),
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
                    reason: body.withholding_reason,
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
        (status = 200, description = "The amounts withheld (`withheld`) or reverted (`reverted`: its purchase was canceled, or stopped withholding the tax, after its month's payable was paid, even in part, so the amount stays there) of the priced purchases in the period (both dates required; by default on the purchase's `competence` month, from the month of `from` to `to`; with `period=purchased_on`, on `purchased_on`), each with its `competence`, `competence_source`, `competence_pending` and `competence_pending_reason`, latest first (`purchased_on`, the purchase's `created_at`, then `id`), each with its own payable of the month (`title_id`, `title_number`, `title_status`, `title_difference`, and `due_on`, the payable's earliest open installment's date or its last one's when all are settled; null while the month has none); canceled ones are left out. `meta.totals` has one line per tax over the whole filtered set: `amount` (withheld and reverted) and `reverted`", body = WithheldAmountListBody),
        (status = 400, description = "Malformed query or a missing date (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page or period, a `period` other than `competence` or `purchased_on`, or a `status` other than `withheld` or `reverted` (`invalid`, with `field`; the status's message is \"Situação inválida.\")", body = ErrorBody),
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
                    period: query.period,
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

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecomputeCompetenceBody {
    #[schema(example = "dry_run")]
    mode: String,
    #[schema(example = "2026-09-01")]
    from: Option<NaiveDate>,
    #[schema(example = "2026-10-31")]
    to: Option<NaiveDate>,
    purchase_ids: Option<Vec<Uuid>>,
    #[serde(default)]
    force: bool,
    #[schema(example = "Notas de outubro conferidas com o contador.")]
    note: Option<String>,
    plan_digest: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecomputeAmountData {
    tax_id: Uuid,
    #[schema(required = true, example = "Funrural")]
    tax_name: Option<String>,
    #[schema(example = 48_900)]
    amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecomputeItemData {
    purchase_id: Uuid,
    purchased_on: NaiveDate,
    producer_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    producer_name: Option<String>,
    #[schema(example = "2026-09-01")]
    competence: NaiveDate,
    #[schema(required = true, example = "2026-10-01")]
    resolved: Option<NaiveDate>,
    #[schema(required = true, example = "fiscal_invoice")]
    source: Option<String>,
    warnings: Vec<CompetenceWarningData>,
    amounts: Vec<RecomputeAmountData>,
    #[schema(example = "move")]
    outcome: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecomputeMonthData {
    tax_id: Uuid,
    #[schema(required = true, example = "Funrural")]
    tax_name: Option<String>,
    #[schema(example = "2026-09-01")]
    month: NaiveDate,
    withheld_before: i64,
    withheld_after: i64,
    #[schema(required = true)]
    payable_id: Option<Uuid>,
    payable_before: i64,
    payable_after: i64,
    settled: i64,
    overpaid_after: i64,
    held_difference: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecomputeGuideAmountsData {
    /// Everything that entered it
    #[schema(example = 48_900)]
    original: i64,
    /// What reversals took from it; never a payment
    #[schema(example = 16_300)]
    reversed: i64,
    #[schema(example = 20_000)]
    paid: i64,
    /// `original` less `reversed` and `paid`
    #[schema(example = 12_600)]
    open: i64,
}

impl From<GuideAmounts> for RecomputeGuideAmountsData {
    fn from(amounts: GuideAmounts) -> Self {
        Self {
            original: amounts.original,
            reversed: amounts.reversed,
            paid: amounts.paid,
            open: amounts.open(),
        }
    }
}

/// One guide of a month of the plan, before and after it
#[derive(Debug, Serialize, ToSchema)]
pub struct RecomputeGuideData {
    tax_id: Uuid,
    #[schema(required = true, example = "Funrural")]
    tax_name: Option<String>,
    #[schema(example = "2026-11-01")]
    month: NaiveDate,
    /// `null` for a guide that only opens when the plan is applied
    #[schema(required = true)]
    title_id: Option<Uuid>,
    #[schema(required = true, example = "Funrural retido em 11/2026")]
    description: Option<String>,
    /// Its place among the month's, 1 the first
    #[schema(example = 1)]
    number: i64,
    before: RecomputeGuideAmountsData,
    after: RecomputeGuideAmountsData,
    /// What would leave it and stays
    #[schema(example = 0)]
    held: i64,
    /// Why `held` stays; `null` only when it is 0
    #[schema(
        required = true,
        example = "Esta guia já foi paga inteira. O imposto fica nela. Confira com o contador."
    )]
    notice: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IgnoredNoteData {
    purchase_id: Uuid,
    #[schema(required = true)]
    document_id: Option<Uuid>,
    #[schema(required = true)]
    invoice_id: Option<Uuid>,
    #[schema(example = "out_of_range")]
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecomputeSummaryData {
    moves: usize,
    forced: usize,
    held: usize,
    emptying: usize,
    held_installments: usize,
    competence_only: usize,
    issue_date_unknown: usize,
    pending_cleared: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecomputeCompetenceData {
    #[schema(example = "dry_run")]
    mode: String,
    plan_digest: String,
    items: Vec<RecomputeItemData>,
    months: Vec<RecomputeMonthData>,
    /// Each guide of those months; absent while guides don't lose by reversal nor open a next one
    #[serde(skip_serializing_if = "Option::is_none")]
    guides: Option<Vec<RecomputeGuideData>>,
    ignored_notes: Vec<IgnoredNoteData>,
    link_suggestions: Vec<Uuid>,
    summary: RecomputeSummaryData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecomputeCompetenceResultBody {
    data: RecomputeCompetenceData,
}

impl RecomputeCompetenceData {
    fn new(result: &RecomputeResult, labels: &Labels) -> Self {
        let tax_name = |id: &Uuid| result.tax_names.get(id).cloned();
        let plan = &result.planned.plan;
        let summary = result.summary;
        Self {
            mode: match result.mode {
                RecomputeMode::DryRun => "dry_run",
                RecomputeMode::Apply => "apply",
            }
            .to_string(),
            plan_digest: result.planned.digest.clone(),
            items: plan
                .items
                .iter()
                .filter_map(|item| {
                    let outcome = item.outcome?;
                    Some(RecomputeItemData {
                        purchase_id: item.purchase_id,
                        purchased_on: item.purchased_on,
                        producer_id: item.producer_id,
                        producer_name: labels.partner(item.producer_id).map(str::to_string),
                        competence: item.competence,
                        resolved: item.resolved,
                        source: item.source.map(|source| source.as_str().to_string()),
                        warnings: item
                            .warnings
                            .iter()
                            .map(CompetenceWarningData::of)
                            .collect(),
                        amounts: item
                            .amounts
                            .iter()
                            .map(|(tax_id, amount)| RecomputeAmountData {
                                tax_id: *tax_id,
                                tax_name: tax_name(tax_id),
                                amount: *amount,
                            })
                            .collect(),
                        outcome: outcome.as_str().to_string(),
                    })
                })
                .collect(),
            months: plan
                .months
                .iter()
                .map(|month| RecomputeMonthData {
                    tax_id: month.tax_id,
                    tax_name: tax_name(&month.tax_id),
                    month: month.month,
                    withheld_before: month.withheld_before,
                    withheld_after: month.withheld_after,
                    payable_id: month.payable_id,
                    payable_before: month.payable_before,
                    payable_after: month.payable_after,
                    settled: month.settled,
                    overpaid_after: month.overpaid_after,
                    held_difference: month.held_difference,
                })
                .collect(),
            guides: (!plan.guides.is_empty()).then(|| {
                plan.guides
                    .iter()
                    .map(|guide| RecomputeGuideData {
                        tax_id: guide.tax_id,
                        tax_name: tax_name(&guide.tax_id),
                        month: guide.month,
                        title_id: guide.guide_id,
                        description: guide.description.clone(),
                        number: guide.number as i64,
                        before: guide.before.into(),
                        after: guide.after.into(),
                        held: guide.held,
                        notice: guide_notice(guide),
                    })
                    .collect()
            }),
            ignored_notes: result
                .planned
                .ignored
                .iter()
                .map(|(purchase_id, note)| {
                    let (document_id, invoice_id) = match note.note {
                        NoteRef::Document(id) => (Some(id), None),
                        NoteRef::Invoice(id) => (None, Some(id)),
                    };
                    IgnoredNoteData {
                        purchase_id: *purchase_id,
                        document_id,
                        invoice_id,
                        reason: note.reason.as_str().to_string(),
                    }
                })
                .collect(),
            link_suggestions: Vec::new(),
            summary: RecomputeSummaryData {
                moves: summary.moves,
                forced: summary.forced,
                held: summary.held,
                emptying: summary.emptying,
                held_installments: summary.held_installments,
                competence_only: summary.competence_only,
                issue_date_unknown: summary.issue_date_unknown,
                pending_cleared: summary.pending_cleared,
            },
        }
    }
}

#[utoipa::path(
    post,
    path = "/purchase-withholdings/recompute-competence",
    operation_id = "finance_purchase_withholding_recompute_competence",
    tag = "finance",
    security(("session" = [])),
    request_body(
        content = RecomputeCompetenceBody,
        description = "`mode` `dry_run` (writes nothing) or `apply` (with the dry run's `plan_digest`); optional `from` and `to` (both or neither) on `purchased_on`; optional `purchase_ids` (up to 500); `force` (default false) with a `note` (required when forced: trimmed, 1 to 10,000 characters, no control characters)"
    ),
    responses(
        (status = 200, description = "The plan (ADR 0028 D7): the purchases whose resolved month differs from their competence or that have a pending, each with its `outcome` (`move`, `forced_move`, `held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`, `held_installments`, `held_period_closed`, `pending_cleared`, `competence_only`, `issue_date_unknown`); per tax and month the withheld total and the payable before and after, what was paid, and the overpaid amount after (a move never leaves a paid month below what was paid, so it stays 0 after a move), and `held_difference`, what the held purchases would change in it if they moved (shown, never applied); `guides`, each guide apart (see `RecomputeGuideData`); without `force`, a month with anything paid never changes and the purchases that would change it are held; `ignored_notes` (never a file name); the `plan_digest` to apply; and the `summary`. `apply` writes every `move` (and `forced_move` when forced) in one transaction; held ones store their pending", body = RecomputeCompetenceResultBody),
        (status = 400, description = "Malformed body or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not the owner, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A purchase in `purchase_ids` that the company doesn't have (`not_found`), or the company is a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The data changed since the dry run (`recompute_plan_changed`, \"Os dados mudaram desde a simulação. Simule de novo antes de aplicar.\"), or a lock wait or a concurrent change (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid `mode`, period, `purchase_ids` (over 500 or repeated), `note` (\"Informe o motivo para mover meses já pagos.\") or a missing `plan_digest` (\"Simule antes de aplicar.\") (`invalid`, with `field`); or more than 5.000 purchases in scope (`recompute_too_large`); or what leaves a guide would be reversed today and today's month is closed (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn recompute_competence(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RecomputeCompetenceBody>,
) -> Result<Json<RecomputeCompetenceResultBody>, UseCaseError> {
    let response = RecomputeCompetenceUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
        finance.competence.clone(),
    )
    .handle(
        &actor,
        RecomputeCompetenceRequest {
            mode: body.mode,
            from: body.from,
            to: body.to,
            purchase_ids: body.purchase_ids,
            force: body.force,
            note: body.note,
            plan_digest: body.plan_digest,
        },
    )
    .await?;
    Ok(Json(RecomputeCompetenceResultBody {
        data: RecomputeCompetenceData::new(&response.data, &response.labels),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WithholdingGuideListQuery {
    /// A date of the first competence month
    #[param(example = "2026-11-01")]
    from: NaiveDate,
    /// A date of the last competence month
    #[param(example = "2026-11-30")]
    to: NaiveDate,
    tax_id: Option<Uuid>,
}

/// A month's withheld-tax payable, whole whatever its purchases; amounts in cents
#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingGuideData {
    title_id: Uuid,
    #[schema(example = "Funrural retido em 11/2026")]
    description: String,
    #[schema(example = "Funrural")]
    tax_name: String,
    #[schema(example = "2026-11-01")]
    competence: NaiveDate,
    /// Its place among the month's, 1 the first
    #[schema(example = 1)]
    number: i64,
    /// Its earliest installment still open, or its last one when all are settled
    #[schema(example = "2026-12-18")]
    due_on: NaiveDate,
    /// Everything that entered it
    #[schema(example = 48_900)]
    original: i64,
    /// What reversals took from it; never a payment
    #[schema(example = 16_300)]
    reversed: i64,
    #[schema(example = 0)]
    paid: i64,
    /// `original` less `reversed` and `paid`
    #[schema(example = 32_600)]
    open: i64,
    /// The part of it that left its purchases after a payment
    #[schema(example = 0)]
    difference: i64,
    /// As its bill's: `open` (nothing paid, even after a reversal), `partial`, `settled` or
    /// `reversed` (emptied by reversals)
    #[schema(example = "open")]
    status: String,
    overdue: bool,
}

impl From<Guide> for WithholdingGuideData {
    fn from(guide: Guide) -> Self {
        Self {
            reversed: guide.reversed,
            paid: guide.paid(),
            open: guide.open(),
            difference: guide.difference,
            status: guide.status().to_string(),
            overdue: guide.is_overdue(today()),
            title_id: guide.title_id,
            description: guide.description,
            tax_name: guide.tax_name,
            competence: guide.month,
            number: guide.number,
            due_on: guide.due_on,
            original: guide.amount,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingGuideListMeta {
    /// `original` less `reversed` of the payables listed
    #[schema(example = 32_600)]
    in_force: i64,
    #[schema(example = 0)]
    paid: i64,
    #[schema(example = 32_600)]
    open: i64,
    #[schema(example = 1)]
    count: i64,
    /// Of `count`, the `reversed` ones
    #[schema(example = 0)]
    reversed_count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingGuideListBody {
    data: Vec<WithholdingGuideData>,
    meta: WithholdingGuideListMeta,
}

#[utoipa::path(
    get,
    path = "/purchase-withholdings/guides",
    operation_id = "finance_guide_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(WithholdingGuideListQuery),
    responses(
        (status = 200, description = "The withheld-tax payables of the competence months from the one of `from` to the one of `to`, of one tax or of all: by month, tax name and number, not paged. `meta` adds up the ones listed", body = WithholdingGuideListBody),
        (status = 400, description = "Malformed query or a missing date (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:read` or `title:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "`to` before `from` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn guides(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<WithholdingGuideListQuery>,
) -> Result<Json<WithholdingGuideListBody>, UseCaseError> {
    let response = ListGuidesUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ListGuidesRequest {
                from: query.from,
                to: query.to,
                tax_id: query.tax_id,
            },
        )
        .await?;
    Ok(Json(WithholdingGuideListBody {
        meta: WithholdingGuideListMeta {
            in_force: response.in_force,
            paid: response.paid,
            open: response.open,
            count: response.data.len() as i64,
            reversed_count: response.reversed_count,
        },
        data: response
            .data
            .into_iter()
            .map(WithholdingGuideData::from)
            .collect(),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GuideWaitingForNoteListQuery {
    /// `open` (the default: something still to pay) or `paid`
    #[param(example = "paid")]
    guides: Option<String>,
    /// A date of the competence month; absent, every month
    #[param(example = "2026-11-01")]
    competence: Option<NaiveDate>,
}

/// A month's withheld-tax payable with purchases whose producer's note is not here yet
#[derive(Debug, Serialize, ToSchema)]
pub struct GuideWaitingForNoteData {
    title_id: Uuid,
    #[schema(example = "Funrural retido em 11/2026")]
    title_description: String,
    /// Its earliest installment still open, or its last one when all are settled
    #[schema(example = "2026-12-18")]
    due_on: NaiveDate,
    /// Nothing is left to pay on it
    guide_paid: bool,
    #[schema(example = 3)]
    purchases_count: i64,
    /// Cents of its tax withheld from those purchases
    #[schema(example = 58_680)]
    amount: i64,
}

impl From<WaitingGuide> for GuideWaitingForNoteData {
    fn from(guide: WaitingGuide) -> Self {
        Self {
            title_id: guide.title_id,
            title_description: guide.title_description,
            due_on: guide.due_on,
            guide_paid: guide.paid,
            purchases_count: guide.purchase_ids.len() as i64,
            amount: guide.amount,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuideWaitingForNoteListMeta {
    /// Purchases of the payables listed, each counted once
    #[schema(example = 3)]
    purchases_count: i64,
    /// Cents of tax withheld from them
    #[schema(example = 58_680)]
    amount: i64,
    /// Competence months of the chosen `guides`, newest first, whatever `competence`
    months: Vec<NaiveDate>,
    /// Purchases waiting in payables already paid, each counted once, whatever the filters
    #[schema(example = 0)]
    paid_purchases_count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuideWaitingForNoteListBody {
    data: Vec<GuideWaitingForNoteData>,
    meta: GuideWaitingForNoteListMeta,
}

#[utoipa::path(
    get,
    path = "/purchase-withholdings/waiting-for-note",
    operation_id = "finance_guide_waiting_for_note_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(GuideWaitingForNoteListQuery),
    responses(
        (status = 200, description = "The months' withheld-tax payables with purchases waiting for the producer's note: a tax withheld in force on a live purchase, whatever its `producer_note`, with no note linked, as its competence month reads it. Earliest due first (`due_on`, `title_description`, then `title_id`). Each payable has its own purchases, so a purchase with two taxes is in two of them", body = GuideWaitingForNoteListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "A `guides` other than `open` or `paid` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn guides_waiting(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<GuideWaitingForNoteListQuery>,
) -> Result<Json<GuideWaitingForNoteListBody>, UseCaseError> {
    let response = ListGuidesWaitingUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ListGuidesWaitingRequest {
                guides: query.guides,
                competence: query.competence,
            },
        )
        .await?;
    Ok(Json(GuideWaitingForNoteListBody {
        data: response
            .data
            .into_iter()
            .map(GuideWaitingForNoteData::from)
            .collect(),
        meta: GuideWaitingForNoteListMeta {
            purchases_count: response.purchases_count,
            amount: response.amount,
            months: response.months,
            paid_purchases_count: response.paid_purchases_count,
        },
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PurchaseWaitingForNoteListQuery {
    title_id: Uuid,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseWaitingForNoteData {
    purchase_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    producer_name: Option<String>,
    purchased_on: NaiveDate,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(example = 2_000_000)]
    gross_value: i64,
    #[schema(example = "Funrural")]
    tax_name: String,
    #[schema(example = "1.63")]
    rate: String,
    #[schema(example = 32_600)]
    amount: i64,
    #[schema(required = true)]
    producer_note: Option<ProducerNoteData>,
}

impl PurchaseWaitingForNoteData {
    fn new(row: WaitingPurchase, labels: &Labels) -> Self {
        Self {
            purchase_id: row.purchase_id,
            producer_name: labels.partner(row.producer_id).map(str::to_string),
            purchased_on: row.purchased_on,
            product_name: labels
                .product(row.product_id)
                .map(|product| product.name.clone()),
            gross_value: row.gross_value,
            tax_name: row.tax_name,
            rate: row.rate.as_decimal(),
            amount: row.amount,
            producer_note: row.producer_note.map(ProducerNoteData::from),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PurchaseWaitingForNoteListBody {
    data: Vec<PurchaseWaitingForNoteData>,
    meta: PageMeta,
}

#[utoipa::path(
    get,
    path = "/purchase-withholdings/waiting-for-note/purchases",
    operation_id = "finance_purchase_waiting_for_note_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(PurchaseWaitingForNoteListQuery),
    responses(
        (status = 200, description = "The purchases of one month's withheld-tax payable that wait for the producer's note, each with that payable's tax, oldest first (`purchased_on`, the purchase's `created_at`, then `id`); empty when none waits or `title_id` is not one of the company's", body = PurchaseWaitingForNoteListBody),
        (status = 400, description = "Malformed query or a missing `title_id` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `purchase:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purchases_waiting(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PurchaseWaitingForNoteListQuery>,
) -> Result<Json<PurchaseWaitingForNoteListBody>, UseCaseError> {
    let response =
        ListPurchasesWaitingUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListPurchasesWaitingRequest {
                    title_id: query.title_id,
                    page: query.page,
                    per_page: query.per_page,
                },
            )
            .await?;
    let labels = response.labels;
    Ok(Json(PurchaseWaitingForNoteListBody {
        data: response
            .data
            .into_iter()
            .map(|row| PurchaseWaitingForNoteData::new(row, &labels))
            .collect(),
        meta: response.meta,
    }))
}
