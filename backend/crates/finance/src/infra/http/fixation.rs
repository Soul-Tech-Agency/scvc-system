use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, TitleSummaryData, fixation_offset_only, fixation_title_status};
use super::sale::SaleNotes;
use crate::application::usecases::Labels;
use crate::application::usecases::fixation::FixationView;
use crate::application::usecases::fixation::get::{GetFixationRequest, GetFixationUseCase};
use crate::application::usecases::fixation::list::{ListFixationsRequest, ListFixationsUseCase};
use crate::application::usecases::fixation::register::{
    RegisterFixationRequest, RegisterFixationUseCase,
};
use crate::application::usecases::fixation::remove::{
    RemoveFixationRequest, RemoveFixationUseCase,
};
use crate::enterprise::entities::fixation::Fixation;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterFixationBody {
    contract_id: Uuid,
    #[schema(example = 60_000_000)]
    quantity: i64,
    #[schema(example = 13_000)]
    price_per_sack: i64,
    #[schema(example = "2026-03-10")]
    fixed_on: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FixationData {
    id: Uuid,
    contract_id: Uuid,
    quantity: i64,
    price_per_sack: i64,
    fixed_on: NaiveDate,
    used_quantity: i64,
    free_quantity: i64,
    #[schema(required = true)]
    receivable_id: Option<Uuid>,
    #[schema(required = true)]
    receivable_amount: Option<i64>,
    #[schema(required = true, example = "open")]
    receivable_status: Option<String>,
    /// The receivable is closed with no money, only by an encontro de contas
    #[schema(required = false)]
    receivable_offset_only: bool,
    /// What an encontro de contas settled of the receivable
    #[schema(required = false)]
    receivable_encontro_amount: i64,
    /// Only for who has `title:read`, as the next two: what was received or deducted from the
    /// receivable, in cents
    #[serde(skip_serializing_if = "Option::is_none")]
    receivable_settled_amount: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    receivable_open_amount: Option<i64>,
    /// The part of `receivable_settled_amount` deducted from the contract's advance; absent at zero,
    /// or without `contract:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    receivable_advance_amount: Option<i64>,
    /// What can be deducted now from the contract's advance; absent when nothing can, or without
    /// `contract:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    receivable_advance_available: Option<i64>,
    created_at: DateTime<Utc>,
}

impl FixationData {
    fn new(view: &FixationView, labels: &Labels) -> Self {
        let fixation = &view.fixation;
        let receivable = labels.title_of(fixation.id());
        let money = TitleSummaryData::of_load(labels, fixation.id(), Some(fixation.contract_id()));
        Self {
            id: fixation.id(),
            contract_id: fixation.contract_id(),
            quantity: fixation.quantity(),
            price_per_sack: fixation.price_per_sack(),
            fixed_on: fixation.fixed_on(),
            used_quantity: view.used_quantity,
            free_quantity: fixation.quantity() - view.used_quantity,
            receivable_id: receivable.map(|title| title.id()),
            receivable_amount: receivable
                .map(|title| title.amount() - labels.reversed_share(title.id(), None)),
            receivable_status: receivable
                .map(|title| fixation_title_status(title, labels).to_string()),
            receivable_encontro_amount: receivable
                .map_or(0, |title| labels.encontro_share(title.id(), None)),
            receivable_offset_only: receivable
                .is_some_and(|title| fixation_offset_only(title, labels)),
            receivable_settled_amount: money.title_settled_amount,
            receivable_open_amount: money.title_open_amount,
            receivable_advance_amount: money.title_advance_amount,
            receivable_advance_available: money.title_advance_available,
            created_at: fixation.created_at(),
        }
    }

    fn removed(fixation: &Fixation) -> Self {
        Self::new(
            &FixationView {
                fixation: fixation.clone(),
                used_quantity: 0,
            },
            &Labels::default(),
        )
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FixationBody {
    data: FixationData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FixationListBody {
    data: Vec<FixationData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FixationListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    contract_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveFixationBody {
    reason: String,
}

#[utoipa::path(
    post,
    path = "/fixations",
    operation_id = "finance_fixation_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per fixation, sent again with every retry of the same request. For 7 days, the same key and body answer the fixation the first request saved, and save nothing")),
    request_body = RegisterFixationBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the fixation the first request saved, as it is now; for a caller without `fixation:read`, `used_quantity` is 0 and the receivable's fields are `null`; nothing is saved", body = FixationBody),
        (status = 201, description = "The fixation of a sale contract a fixar, at the buyer's price; it prices the contract's sales waiting for a price, oldest first, and its receivable is generated with their value, due by the contract's payment modality", body = FixationBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `fixation:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract or a sale changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A purchase contract or one with a fixed price (`fixation_not_allowed`), a closed contract (`contract_closed`), more than both the contract's quantity and what was delivered on it (`fixation_exceeds_contract`), or invalid data (`invalid`, with `field`), such as a date in the future; the `Idempotency-Key` already saved a fixation with another body (`idempotency_key_reused`), or that fixation was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterFixationBody>,
) -> Result<(StatusCode, Json<FixationBody>), UseCaseError> {
    let response =
        RegisterFixationUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterFixationRequest {
                    retry,
                    contract_id: body.contract_id,
                    quantity: body.quantity,
                    price_per_sack: body.price_per_sack,
                    fixed_on: body.fixed_on,
                },
            )
            .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(FixationBody {
            data: FixationData::new(&response.data, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/fixations",
    operation_id = "finance_fixation_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(FixationListQuery),
    responses(
        (status = 200, description = "The company's fixations, latest first (`fixed_on`, `created_at`, then `id`), each with the quantity sales took from it and its receivable", body = FixationListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `fixation:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<FixationListQuery>,
) -> Result<Json<FixationListBody>, UseCaseError> {
    let response = ListFixationsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListFixationsRequest {
                page: query.page,
                per_page: query.per_page,
                contract_id: query.contract_id,
            },
        )
        .await?;
    Ok(Json(FixationListBody {
        data: response
            .data
            .iter()
            .map(|view| FixationData::new(view, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/fixations/{id}",
    operation_id = "finance_fixation_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The fixation's id")),
    responses(
        (status = 200, description = "The fixation", body = FixationBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `fixation:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such fixation in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<FixationBody>, UseCaseError> {
    let response = GetFixationUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetFixationRequest { id })
        .await?;
    Ok(Json(FixationBody {
        data: FixationData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    delete,
    path = "/fixations/{id}",
    operation_id = "finance_fixation_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The fixation's id")),
    request_body(content = Option<RemoveFixationBody>, description = "Optional: why it is removed, 10 to 5,000 characters, kept in the history"),
    responses(
        (status = 200, description = "The fixation as it was before it was deleted, with its receivable", body = FixationBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `fixation:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such fixation in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A sale took it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A sale it gave the price to has an NF-e authorized or in processing (`sale_invoiced`, with `invoice_id` and `invoice_number` of each note in `error.details` for who has `invoice:read`; cancel it first); its receivable has settlements (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), or got its first Não cobrado or encontro at the same time (`title_has_offset_history`: ask again)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    Extension(SaleNotes(notes)): Extension<SaleNotes>,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<RemoveFixationBody>>,
) -> Result<Json<FixationBody>, UseCaseError> {
    let reason = body.map(|ApiJson(body)| body.reason);
    let response =
        RemoveFixationUseCase::new(finance.repositories.clone(), finance.ports.clone(), notes)
            .handle(&actor, RemoveFixationRequest { id, reason })
            .await?;
    Ok(Json(FixationBody {
        data: FixationData::removed(&response.data),
    }))
}
