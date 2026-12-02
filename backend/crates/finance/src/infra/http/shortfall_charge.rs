use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{Finance, FinanceState, TitleSummaryData};
use crate::application::usecases::Labels;
use crate::application::usecases::shortfall_charge::approve::{
    ApproveShortfallChargeRequest, ApproveShortfallChargeUseCase,
};
use crate::application::usecases::shortfall_charge::dismiss::{
    DismissShortfallChargeRequest, DismissShortfallChargeUseCase,
};
use crate::application::usecases::shortfall_charge::get::{
    GetShortfallChargeRequest, GetShortfallChargeUseCase,
};
use crate::application::usecases::shortfall_charge::list::{
    ListShortfallChargesRequest, ListShortfallChargesUseCase,
};
use crate::application::usecases::shortfall_charge::{ShortfallChargeView, view_one};
use crate::enterprise::entities::waiver_shortfall_charge::ShortfallReduction;
use crate::enterprise::value_objects::money::value_of;

/// One reduction of a pending charge's quantity (ADR 0034 D15.3, Q-W15), oldest first
#[derive(Debug, Serialize, ToSchema)]
pub struct ShortfallReductionData {
    #[schema(example = 1_200_000)]
    quantity_before: i64,
    #[schema(example = 600_000)]
    quantity_after: i64,
    /// `ticket_linked`, `ticket_corrected_up`, `withdrawal_canceled` or `withdrawal_reversed`
    #[schema(example = "ticket_linked")]
    cause: &'static str,
    /// The cause's text, as a cancel's `reason` shows it
    #[schema(example = "Novo ticket vinculado ao contrato")]
    cause_text: &'static str,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true, example = "48213")]
    ticket_scale_code: Option<String>,
    #[schema(required = true)]
    withdrawal_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    /// Who linked or canceled; `null` for the system or a member no longer found
    #[schema(required = true, example = "Ana Souza")]
    created_by_name: Option<String>,
}

impl ShortfallReductionData {
    fn new(reduction: &ShortfallReduction, labels: &Labels) -> Self {
        Self {
            quantity_before: reduction.quantity_before,
            quantity_after: reduction.quantity_after,
            cause: reduction.cause.as_str(),
            cause_text: reduction.cause.reason(),
            ticket_id: reduction.ticket_id,
            ticket_scale_code: reduction
                .ticket_id
                .and_then(|id| labels.ticket(id))
                .map(str::to_string),
            withdrawal_id: reduction.withdrawal_id,
            created_at: reduction.created_at,
            created_by_name: reduction
                .created_by
                .and_then(|id| labels.member(id))
                .map(str::to_string),
        }
    }
}

/// A waiver shortfall charge (ADR 0034 D15.3): quantities in grams, money in cents
#[derive(Debug, Serialize, ToSchema)]
pub struct ShortfallChargeData {
    id: Uuid,
    service_contract_id: Uuid,
    /// The contract's number; `null` without `service_contract:read`
    #[schema(required = true, example = "005/2026")]
    service_contract_number: Option<String>,
    partner_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    partner_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    /// The current quantity, lowered by each reduction
    #[schema(example = 600_000)]
    quantity: i64,
    /// The quantity when created, never changed
    #[schema(example = 1_200_000)]
    original_quantity: i64,
    /// Whether it was reduced at least once
    reduced: bool,
    /// `ticket_unlinked` or `ticket_corrected`
    #[schema(example = "ticket_unlinked")]
    origin: &'static str,
    ticket_id: Uuid,
    #[schema(required = true, example = "48213")]
    ticket_scale_code: Option<String>,
    /// The fee per saca: the Settings fee copied at creation, or the one set on approval
    #[schema(required = true, example = 350)]
    fee_per_sack: Option<i64>,
    /// `quantity × fee_per_sack / 60 000`, half up; `null` while no fee is known
    #[schema(required = true, example = 3_500)]
    value: Option<i64>,
    /// `pending`, `approved`, `dismissed` or `canceled`
    #[schema(example = "pending")]
    status: &'static str,
    #[schema(required = true)]
    due_on: Option<NaiveDate>,
    /// While pending: the approval date in Brasília plus the Settings
    /// `shortfall_charge_term_business_days`, for the approve dialog
    #[schema(required = true)]
    proposed_due_on: Option<NaiveDate>,
    /// The dismissal's reason, or the system's text of an automatic cancel
    #[schema(required = true, example = "Cliente parceiro")]
    reason: Option<String>,
    /// What canceled it automatically; `null` unless `canceled`
    #[schema(required = true, example = "ticket_linked")]
    cancel_cause: Option<&'static str>,
    #[schema(required = true)]
    created_by: Option<Uuid>,
    /// Who unlinked; `null` for the system (a correction at the scale)
    #[schema(required = true, example = "Ana Souza")]
    created_by_name: Option<String>,
    #[schema(required = true)]
    decided_by: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    decided_by_name: Option<String>,
    #[schema(required = true)]
    decided_at: Option<DateTime<Utc>>,
    /// The receivable, when approved with a value
    #[serde(flatten)]
    title: TitleSummaryData,
    /// `get`, approve and dismiss answers only: its reductions, oldest first
    #[serde(skip_serializing_if = "Option::is_none")]
    reductions: Option<Vec<ShortfallReductionData>>,
    version: i64,
    created_at: DateTime<Utc>,
}

impl ShortfallChargeData {
    pub fn new(view: &ShortfallChargeView, labels: &Labels, actor: &Actor) -> Self {
        let charge = &view.charge;
        let member = |id: Option<Uuid>| id.and_then(|id| labels.member(id)).map(str::to_string);
        Self {
            id: charge.id(),
            service_contract_id: charge.service_contract_id(),
            service_contract_number: actor
                .has("service_contract:read")
                .then_some(charge.service_contract_id())
                .and_then(|id| labels.service_contract_number(id))
                .map(str::to_string),
            partner_id: charge.partner_id(),
            partner_name: labels.partner(charge.partner_id()).map(str::to_string),
            product_id: charge.product_id(),
            product_name: labels
                .product(charge.product_id())
                .map(|product| product.name.clone()),
            quantity: charge.quantity(),
            original_quantity: charge.original_quantity(),
            reduced: charge.quantity() < charge.original_quantity(),
            origin: charge.origin().as_str(),
            ticket_id: charge.ticket_id(),
            ticket_scale_code: labels.ticket(charge.ticket_id()).map(str::to_string),
            fee_per_sack: charge.fee_per_sack(),
            value: charge
                .fee_per_sack()
                .and_then(|fee| value_of(charge.quantity(), fee).ok()),
            status: charge.status().as_str(),
            due_on: charge.due_on(),
            proposed_due_on: view.proposed_due_on,
            reason: charge.reason().map(str::to_string),
            cancel_cause: charge
                .cancel_subject()
                .map(|subject| subject.cause.as_str()),
            created_by: charge.created_by(),
            created_by_name: member(charge.created_by()),
            decided_by: charge.decided_by(),
            decided_by_name: member(charge.decided_by()),
            decided_at: charge.decided_at(),
            title: TitleSummaryData::from_labels(labels, charge.id()),
            reductions: view.reductions.as_ref().map(|reductions| {
                reductions
                    .iter()
                    .map(|reduction| ShortfallReductionData::new(reduction, labels))
                    .collect()
            }),
            version: charge.version(),
            created_at: charge.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShortfallChargeBody {
    data: ShortfallChargeData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShortfallChargeListBody {
    data: Vec<ShortfallChargeData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ShortfallChargeListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    /// `pending`, `approved`, `dismissed` or `canceled`
    #[param(example = "pending")]
    status: Option<String>,
    service_contract_id: Option<Uuid>,
    partner_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApproveShortfallChargeBody {
    version: i64,
    /// Required when the charge has no fee; > 0
    #[schema(example = 350)]
    fee_per_sack: Option<i64>,
    /// Not before today (Brasília); default `proposed_due_on`
    #[schema(example = "2026-12-09")]
    due_on: Option<NaiveDate>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DismissShortfallChargeBody {
    version: i64,
    /// Free text, 1 to 500 characters after trimming, no control character (personal data)
    #[schema(example = "Cliente parceiro")]
    reason: String,
}

pub async fn answer(
    finance: &Finance,
    actor: &Actor,
    charge: crate::enterprise::entities::waiver_shortfall_charge::WaiverShortfallCharge,
) -> Result<Json<ShortfallChargeBody>, UseCaseError> {
    let (view, labels) = view_one(
        &finance.repositories,
        &finance.ports,
        actor.company_id(),
        charge,
    )
    .await?;
    Ok(Json(ShortfallChargeBody {
        data: ShortfallChargeData::new(&view, &labels, actor),
    }))
}

#[utoipa::path(
    get,
    path = "/waiver-shortfall-charges",
    operation_id = "finance_waiver_shortfall_charge_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(ShortfallChargeListQuery),
    responses(
        (status = 200, description = "The company's waiver shortfall charges, newest first (`created_at DESC, id DESC`), without their reductions (`reduced` tells whether there are any)", body = ShortfallChargeListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "An unknown `status` or a page out of range (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ShortfallChargeListQuery>,
) -> Result<Json<ShortfallChargeListBody>, UseCaseError> {
    let response =
        ListShortfallChargesUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListShortfallChargesRequest {
                    page: query.page,
                    per_page: query.per_page,
                    status: query.status,
                    service_contract_id: query.service_contract_id,
                    partner_id: query.partner_id,
                },
            )
            .await?;
    Ok(Json(ShortfallChargeListBody {
        data: response
            .data
            .iter()
            .map(|view| ShortfallChargeData::new(view, &response.labels, &actor))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/waiver-shortfall-charges/{id}",
    operation_id = "finance_waiver_shortfall_charge_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The charge's id")),
    responses(
        (status = 200, description = "The charge with its reductions, oldest first", body = ShortfallChargeBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such charge in the company, or a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ShortfallChargeBody>, UseCaseError> {
    let response =
        GetShortfallChargeUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, GetShortfallChargeRequest { id })
            .await?;
    Ok(Json(ShortfallChargeBody {
        data: ShortfallChargeData::new(&response.data, &response.labels, &actor),
    }))
}

#[utoipa::path(
    post,
    path = "/waiver-shortfall-charges/{id}/approve",
    operation_id = "finance_waiver_shortfall_charge_approve",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The charge's id")),
    request_body(
        content = ApproveShortfallChargeBody,
        description = "`version` is the charge's current one. The receivable values the current quantity at `fee_per_sack` (required when the charge has none), due on `due_on` (default the proposed date); a value of 0 creates no receivable"
    ),
    responses(
        (status = 200, description = "The charge, approved, with its receivable", body = ShortfallChargeBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither the owner nor `withdrawal:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such charge in the company, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A stale `version`: the charge was reduced, canceled or decided meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not pending (`shortfall_charge_decided`); no fee, a fee not above 0 or above the cap, or a due date before today (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn approve(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ApproveShortfallChargeBody>,
) -> Result<Json<ShortfallChargeBody>, UseCaseError> {
    let response =
        ApproveShortfallChargeUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ApproveShortfallChargeRequest {
                    id,
                    version: body.version,
                    fee_per_sack: body.fee_per_sack,
                    due_on: body.due_on,
                },
            )
            .await?;
    answer(&finance, &actor, response.data).await
}

#[utoipa::path(
    post,
    path = "/waiver-shortfall-charges/{id}/dismiss",
    operation_id = "finance_waiver_shortfall_charge_dismiss",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The charge's id")),
    request_body(
        content = DismissShortfallChargeBody,
        description = "`version` is the charge's current one; nothing is charged and the dismissed sacas are never charged again"
    ),
    responses(
        (status = 200, description = "The charge, dismissed", body = ShortfallChargeBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither the owner nor `withdrawal:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such charge in the company, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A stale `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not pending (`shortfall_charge_decided`); a blank, too long or control-character reason (`invalid` on `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn dismiss(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<DismissShortfallChargeBody>,
) -> Result<Json<ShortfallChargeBody>, UseCaseError> {
    let response = DismissShortfallChargeUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            DismissShortfallChargeRequest {
                id,
                version: body.version,
                reason: body.reason,
            },
        )
        .await?;
    answer(&finance, &actor, response.data).await
}
