use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson, error_response};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::InventoryState;
use super::movement::{NegativeBalanceData, negative_balances_data};
use crate::application::repositories::traits::movement_repository::NegativeBalance;
use crate::application::usecases::Labels;
use crate::application::usecases::grain_debt::charge::{ChargeGrainDebtRequest, GRAIN_DEBT};
use crate::application::usecases::grain_debt::history::{
    GrainDebtHistoryAction, GrainDebtHistoryRequest, GrainDebtHistoryResponse,
};
use crate::application::usecases::grain_debt::list::{GrainDebt, ListGrainDebtsRequest};
use crate::application::usecases::grain_debt::offset::OffsetGrainDebtRequest;
use crate::application::usecases::grain_debt::reverse_waiver::ReverseGrainDebtWaiverRequest;
use crate::application::usecases::grain_debt::summary::GrainDebtSummaryRequest;
use crate::application::usecases::grain_debt::waive::WaiveGrainDebtRequest;
use crate::enterprise::entities::grain_debt_action::GrainDebtAction;
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;

pub(super) fn product_name(labels: &Labels, id: Uuid) -> String {
    labels
        .product(id)
        .map(|product| product.name().to_string())
        .unwrap_or_default()
}

pub(super) fn harvest_name(labels: &Labels, id: Option<Uuid>) -> Option<String> {
    id.and_then(|id| labels.harvest(id))
        .map(|harvest| harvest.name().to_string())
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GrainDebtStatusData {
    Open,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtActionsData {
    charge: bool,
    offset: bool,
    waive: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtOffsetSourceData {
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Milho 2026/27")]
    harvest_name: Option<String>,
    #[schema(minimum = 1, example = 9_000_000)]
    quantity: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtData {
    owner_id: Uuid,
    #[schema(required = true, example = "P1")]
    owner_name: Option<String>,
    owner_is_shareholder: bool,
    product_id: Uuid,
    #[schema(example = "Milho")]
    product_name: String,
    #[schema(example = "grain")]
    category: String,
    #[schema(example = "kilogram")]
    unit: String,
    is_residue: bool,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Milho 2025/26")]
    harvest_name: Option<String>,
    #[schema(minimum = 1, example = 18_000_000)]
    open_quantity: i64,
    status: GrainDebtStatusData,
    actions: GrainDebtActionsData,
    offset_sources: Vec<GrainDebtOffsetSourceData>,
}

impl GrainDebtData {
    fn new(row: &GrainDebt, labels: &Labels) -> Self {
        let product = labels.product(row.debt.product_id);
        Self {
            owner_id: row.debt.owner_id,
            owner_name: labels.partner(row.debt.owner_id).map(str::to_string),
            owner_is_shareholder: row.owner_is_shareholder,
            product_id: row.debt.product_id,
            product_name: product_name(labels, row.debt.product_id),
            category: product
                .map(|product| product.category().category().to_string())
                .unwrap_or_default(),
            unit: product
                .map(|product| product.unit().as_str().to_string())
                .unwrap_or_default(),
            is_residue: row.is_residue,
            harvest_id: row.debt.harvest_id,
            harvest_name: harvest_name(labels, row.debt.harvest_id),
            open_quantity: row.debt.open_quantity,
            status: GrainDebtStatusData::Open,
            actions: GrainDebtActionsData {
                charge: row.actions.charge,
                offset: row.actions.offset,
                waive: row.actions.waive,
            },
            offset_sources: row
                .offset_sources
                .iter()
                .map(|source| GrainDebtOffsetSourceData {
                    harvest_id: source.harvest_id,
                    harvest_name: harvest_name(labels, source.harvest_id),
                    quantity: source.quantity,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtListBody {
    data: Vec<GrainDebtData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GrainDebtListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    product_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/grain-debts",
    operation_id = "inventory_grain_debt_list",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(GrainDebtListQuery),
    responses(
        (status = 200, description = "The open grain debts of the active company: each partner's balance below zero, of any product, per product and harvest (`harvest_id` null is \"Sem safra\"), ordered by `open_quantity` (grams, positive) from the largest, then by owner name. `is_residue` marks a product that is some grain's residue product; `owner_is_shareholder` a sócio. `actions` says what the caller may start on the row (the server still checks every write): `charge` for a grain, or a residue product once its charge is on, by the owner, in person; `offset` for a grain, only by the owner, in person; `waive` only by the owner; all false for an integration key or an assistant connection", body = GrainDebtListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `stock_balance:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<GrainDebtListQuery>,
) -> Result<Json<GrainDebtListBody>, UseCaseError> {
    let response = usecases
        .list_grain_debts
        .handle(
            &actor,
            ListGrainDebtsRequest {
                page: query.page,
                per_page: query.per_page,
                product_id: query.product_id,
                owner_id: query.owner_id,
                harvest_id: query.harvest_id,
            },
        )
        .await?;
    Ok(Json(GrainDebtListBody {
        data: response
            .data
            .iter()
            .map(|row| GrainDebtData::new(row, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtSummaryData {
    product_id: Uuid,
    #[schema(example = "Milho")]
    product_name: String,
    #[schema(example = "grain")]
    category: String,
    #[schema(example = "kilogram")]
    unit: String,
    #[schema(minimum = 0, example = 18_000_000)]
    open_quantity: i64,
    #[schema(example = -1_200_000)]
    system_total_quantity: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtSummaryBody {
    data: Vec<GrainDebtSummaryData>,
}

#[utoipa::path(
    get,
    path = "/grain-debts/summary",
    operation_id = "inventory_grain_debt_summary",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "One row per product of the active company with an open debt, by product name, ignoring the list filters, with the product's `category` as stored (`grain` is shown in sacks): `open_quantity` is the sum of the partners' balances below zero (grams, positive or 0) and `system_total_quantity` the signed sum of every balance of the product (the company's own and every partner's, every harvest)", body = GrainDebtSummaryBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `stock_balance:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn summary(
    State(usecases): InventoryState,
    actor: Actor,
) -> Result<Json<GrainDebtSummaryBody>, UseCaseError> {
    let response = usecases
        .grain_debt_summary
        .handle(&actor, GrainDebtSummaryRequest)
        .await?;
    Ok(Json(GrainDebtSummaryBody {
        data: response
            .data
            .iter()
            .map(|totals| GrainDebtSummaryData {
                product_id: totals.product_id,
                product_name: product_name(&response.labels, totals.product_id),
                category: response
                    .labels
                    .product(totals.product_id)
                    .map(|product| product.category().category().to_string())
                    .unwrap_or_default(),
                unit: response
                    .labels
                    .product(totals.product_id)
                    .map(|product| product.unit().as_str().to_string())
                    .unwrap_or_default(),
                open_quantity: totals.open_quantity,
                system_total_quantity: totals.system_total_quantity,
            })
            .collect(),
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GrainDebtHistoryActionData {
    Charged,
    Waived,
    PaidWithGrain,
    Covered,
}

impl From<GrainDebtHistoryActionData> for GrainDebtHistoryAction {
    fn from(action: GrainDebtHistoryActionData) -> Self {
        match action {
            GrainDebtHistoryActionData::Charged => GrainDebtHistoryAction::Charged,
            GrainDebtHistoryActionData::Waived => GrainDebtHistoryAction::Waived,
            GrainDebtHistoryActionData::PaidWithGrain => GrainDebtHistoryAction::PaidWithGrain,
            GrainDebtHistoryActionData::Covered => GrainDebtHistoryAction::Covered,
        }
    }
}

impl From<GrainDebtHistoryAction> for GrainDebtHistoryActionData {
    fn from(action: GrainDebtHistoryAction) -> Self {
        match action {
            GrainDebtHistoryAction::Charged => GrainDebtHistoryActionData::Charged,
            GrainDebtHistoryAction::Waived => GrainDebtHistoryActionData::Waived,
            GrainDebtHistoryAction::PaidWithGrain => GrainDebtHistoryActionData::PaidWithGrain,
            GrainDebtHistoryAction::Covered => GrainDebtHistoryActionData::Covered,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GrainDebtHistorySourceData {
    Offset,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtReversedData {
    at: DateTime<Utc>,
    #[schema(required = true)]
    by_name: Option<String>,
    #[schema(required = true)]
    reason: Option<String>,
    reversal_movement_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtHistoryEntryData {
    #[schema(required = true)]
    action_id: Option<Uuid>,
    action: GrainDebtHistoryActionData,
    #[schema(required = true)]
    source: Option<GrainDebtHistorySourceData>,
    occurred_at: DateTime<Utc>,
    #[schema(required = true)]
    user_name: Option<String>,
    owner_id: Uuid,
    #[schema(required = true)]
    owner_name: Option<String>,
    product_id: Uuid,
    #[schema(example = "Milho")]
    product_name: String,
    #[schema(example = "grain")]
    category: String,
    #[schema(example = "kilogram")]
    unit: String,
    is_residue: bool,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true)]
    harvest_name: Option<String>,
    #[schema(required = true)]
    from_harvest_id: Option<Uuid>,
    #[schema(required = true)]
    from_harvest_name: Option<String>,
    #[schema(example = 6_000_000)]
    quantity: i64,
    #[schema(required = true, example = 6_000)]
    price_per_sack: Option<i64>,
    #[schema(required = true, example = 600_000)]
    value: Option<i64>,
    #[schema(required = true)]
    title_id: Option<Uuid>,
    #[schema(required = true)]
    reason: Option<String>,
    #[schema(required = true, example = 12_000)]
    reference_price_per_sack: Option<i64>,
    #[schema(required = true, example = 1_200_000)]
    reference_value: Option<i64>,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true)]
    ticket_code: Option<String>,
    movement_id: Uuid,
    #[schema(required = true)]
    reversed: Option<GrainDebtReversedData>,
}

impl GrainDebtHistoryEntryData {
    fn new(action: &GrainDebtAction, response: &GrainDebtHistoryResponse) -> Self {
        let labels = &response.labels;
        let user = |id: Uuid| {
            response
                .users
                .get(&id)
                .cloned()
                .filter(|_| response.shows_people)
        };
        let reason = |value: Option<String>| value.filter(|_| response.shows_people);
        let money = |value: Option<i64>| value.filter(|_| response.shows_money);
        let is_grain = labels
            .product(action.product_id())
            .is_some_and(|product| product.is_grain());
        Self {
            action_id: Some(action.id()),
            action: GrainDebtHistoryAction::from(action.kind()).into(),
            source: (action.kind() == GrainDebtActionKind::Offset)
                .then_some(GrainDebtHistorySourceData::Offset),
            occurred_at: action.created_at(),
            user_name: user(action.created_by()),
            owner_id: action.owner_id(),
            owner_name: labels.partner(action.owner_id()).map(str::to_string),
            product_id: action.product_id(),
            product_name: product_name(labels, action.product_id()),
            category: labels
                .product(action.product_id())
                .map(|product| product.category().category().to_string())
                .unwrap_or_default(),
            unit: labels
                .product(action.product_id())
                .map(|product| product.unit().as_str().to_string())
                .unwrap_or_default(),
            is_residue: response.residues.contains(&action.product_id()),
            harvest_id: action.harvest_id(),
            harvest_name: harvest_name(labels, action.harvest_id()),
            from_harvest_id: action.source_harvest_id(),
            from_harvest_name: harvest_name(labels, action.source_harvest_id()),
            quantity: action.quantity(),
            price_per_sack: money(action.price_per_sack()),
            value: money(action.value()),
            title_id: response
                .titles
                .get(&action.movement_id())
                .copied()
                .filter(|_| response.shows_money),
            reason: reason(action.reason().map(str::to_string)),
            reference_price_per_sack: action
                .reference()
                .price_per_sack
                .filter(|_| response.shows_board_price),
            reference_value: action
                .reference_value()
                .filter(|_| is_grain && response.shows_board_price),
            ticket_id: None,
            ticket_code: None,
            movement_id: action.movement_id(),
            reversed: action.reversal().map(|reversal| GrainDebtReversedData {
                at: reversal.reversed_at,
                by_name: user(reversal.reversed_by),
                reason: reason(reversal.reason.clone()),
                reversal_movement_id: reversal.movement_id,
            }),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChargeGrainDebtBody {
    owner_id: Uuid,
    product_id: Uuid,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(minimum = 1, example = 6_000_000)]
    quantity: i64,
    #[schema(minimum = 1, example = 6_000)]
    price_per_sack: i64,
    #[schema(minimum = 1, example = 18_000_000)]
    expected_open_quantity: i64,
    #[serde(default)]
    #[schema(example = "2026-12-16")]
    due_on: Option<NaiveDate>,
    #[serde(default)]
    #[schema(example = true)]
    confirmed: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtActionBody {
    data: GrainDebtHistoryEntryData,
    /// The company's own balance the action left below zero; absent when none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    negative_balances: Vec<NegativeBalanceData>,
}

#[utoipa::path(
    post,
    path = "/grain-debts/charge",
    operation_id = "inventory_grain_debt_charge",
    tag = "inventory",
    security(("session" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per charge, sent again with every retry of the same request. For 7 days, the same key and body answer the charge the first request saved, and save nothing")),
    request_body(
        content = ChargeGrainDebtBody,
        description = "Charges part or all of one open grain debt in money (\"Cobrar\"): `quantity` in grams, at most the open quantity; `price_per_sack` in cents per 60 kg sack; `expected_open_quantity` is the open quantity the screen showed; `due_on` (optional, from the charge date to a year after) is the receivable's due date, the charge date when absent; `confirmed` must be `true`: the charge cannot be reversed for now. Any other field answers 400"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the charge the first request saved; nothing is saved", body = GrainDebtActionBody),
        (status = 201, description = "The charge, as a history entry: one `Sale` transfer of the company's own stock to the partner (same product and harvest), which `finance` prices at `price_per_sack` with no markup; the board price in effect, if any, is recorded as `reference_price_per_sack`", body = GrainDebtActionBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the company's owner charges a grain debt, in person: a member, an integration key or an assistant connection gets `forbidden`", body = ErrorBody),
        (status = 404, description = "The partner, the product or the harvest (of the product's crop) is not in the company (`not_found`), or the balance is no longer below zero (`grain_debt_not_found`)", body = ErrorBody),
        (status = 409, description = "The open quantity is no longer `expected_open_quantity` (`grain_debt_changed`)", body = ErrorBody),
        (status = 422, description = "`invalid` (with `field`); `grain_debt_charge_unconfirmed` without `confirmed: true`; `grain_debt_charge_value_too_small` when quantity × price is under R$ 0,01; `residue_debt_grain_only` for a residue product while its charge is off; `grain_debt_charge_not_grain`; `grain_debt_exceeded` (field `quantity`); `insufficient_stock` when the company's own stock is short of a residue (with `balance`); `period_closed`, with the month, when the current month is closed in the financeiro; the `Idempotency-Key` already saved a charge with another body (`idempotency_key_reused`), or that charge was reversed since (`idempotency_record_removed`). Nothing is written", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn charge(
    State(usecases): InventoryState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<ChargeGrainDebtBody>,
) -> Response {
    let result = usecases
        .charge_grain_debt
        .handle(
            &actor,
            ChargeGrainDebtRequest {
                owner_id: body.owner_id,
                product_id: body.product_id,
                harvest_id: body.harvest_id,
                quantity: body.quantity,
                price_per_sack: body.price_per_sack,
                expected_open_quantity: body.expected_open_quantity,
                due_on: body.due_on,
                confirmed: body.confirmed,
                retry,
            },
        )
        .await;
    let response = match result {
        Ok(response) => response,
        Err(UseCaseError::NotFound(GRAIN_DEBT)) => {
            return error_response(
                StatusCode::NOT_FOUND,
                "grain_debt_not_found",
                "Esta dívida já foi resolvida.",
            );
        }
        Err(other) => return other.into_response(),
    };
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    match response.data.data.first() {
        Some(action) => (
            status,
            Json(GrainDebtActionBody {
                data: GrainDebtHistoryEntryData::new(action, &response.data),
                negative_balances: negative_balances_data(
                    response.negative_balance.as_slice(),
                    true,
                ),
            }),
        )
            .into_response(),
        None => UseCaseError::NotFound("grain_debt_action").into_response(),
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainDebtHistoryBody {
    data: Vec<GrainDebtHistoryEntryData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GrainDebtHistoryQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "2026-12-01T00:00:00-03:00")]
    from: Option<DateTime<Utc>>,
    #[param(example = "2026-12-31T23:59:59-03:00")]
    to: Option<DateTime<Utc>>,
    product_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    action: Option<GrainDebtHistoryActionData>,
}

#[utoipa::path(
    get,
    path = "/grain-debts/history",
    operation_id = "inventory_grain_debt_history",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(GrainDebtHistoryQuery),
    responses(
        (status = 200, description = "The grain-debt actions of the active company, newest first, `from` and `to` included, each with the product's `category` and `unit` as stored (only `grain` is counted in sacks): a charge is `charged`, a waiver `waived` (with its `reason`), an offset `paid_with_grain` with `source` `offset`; the entries that covered a debt with a delivery or another movement are not listed yet, so `covered` answers none. `price_per_sack`, `value` (the charge's receivable in cents, rounded half up per 60 kg sack) and `title_id` (null until finance applies the charge) are null unless the caller is the owner or has `title:read`. `reference_price_per_sack` is the board price read when the action was registered; `reference_value` values a grain waiver at it (null without one); both are null unless the caller is the owner or has `board_price:read` or `title:read`. `reversed` is null until the action is reversed. `user_name`, `reason`, `reversed.by_name` and `reversed.reason` are null for an integration key: only people see them. `is_residue` is read now, not when the action was registered: a `waived` of a residue is a donation (\"Doação\")", body = GrainDebtHistoryBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `stock_balance:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or a period that ends before it starts (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn history(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<GrainDebtHistoryQuery>,
) -> Result<Json<GrainDebtHistoryBody>, UseCaseError> {
    let response = usecases
        .grain_debt_history
        .handle(
            &actor,
            GrainDebtHistoryRequest {
                page: query.page,
                per_page: query.per_page,
                from: query.from,
                to: query.to,
                product_id: query.product_id,
                owner_id: query.owner_id,
                action: query.action.map(GrainDebtHistoryAction::from),
            },
        )
        .await?;
    Ok(Json(GrainDebtHistoryBody {
        data: response
            .data
            .iter()
            .map(|action| GrainDebtHistoryEntryData::new(action, &response))
            .collect(),
        meta: response.meta,
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use shared_kernel::PageRequest;

    use super::*;
    use crate::enterprise::entities::grain_debt_action::{
        GrainDebtActionRecord, GrainDebtActionReversal,
    };

    fn waiver(by: Uuid) -> GrainDebtAction {
        GrainDebtAction::restore(GrainDebtActionRecord {
            id: Uuid::now_v7(),
            kind: GrainDebtActionKind::Waive,
            owner_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: None,
            from_harvest_id: None,
            quantity: 6_000_000,
            price_per_sack: None,
            due_on: None,
            reference_board_price_id: None,
            reference_price_per_sack: None,
            reason: Some("Acordo com o produtor".to_string()),
            movement_id: Uuid::now_v7(),
            created_by: by,
            created_at: Utc::now(),
            reversal: Some(GrainDebtActionReversal {
                movement_id: Uuid::now_v7(),
                reversed_by: by,
                reversed_at: Utc::now(),
                reason: Some("Lançado por engano".to_string()),
            }),
        })
        .unwrap()
    }

    fn entry(shows_people: bool) -> GrainDebtHistoryEntryData {
        let by = Uuid::now_v7();
        let action = waiver(by);
        let response = GrainDebtHistoryResponse {
            data: Vec::new(),
            labels: Labels::default(),
            residues: HashSet::new(),
            users: HashMap::from([(by, "Dono".to_string())]),
            titles: HashMap::new(),
            shows_money: false,
            shows_board_price: false,
            shows_people,
            meta: PageMeta::new(&PageRequest::new(None, None).unwrap(), 1),
        };
        GrainDebtHistoryEntryData::new(&action, &response)
    }

    #[test]
    fn an_integration_key_gets_null_names_and_reasons() {
        let entry = entry(false);

        let reversed = entry.reversed.unwrap();
        assert_eq!(entry.user_name, None);
        assert_eq!(entry.reason, None);
        assert_eq!(reversed.by_name, None);
        assert_eq!(reversed.reason, None);
    }

    #[test]
    fn a_person_sees_the_names_and_the_reasons() {
        let entry = entry(true);

        let reversed = entry.reversed.unwrap();
        assert_eq!(entry.user_name.as_deref(), Some("Dono"));
        assert_eq!(entry.reason.as_deref(), Some("Acordo com o produtor"));
        assert_eq!(reversed.by_name.as_deref(), Some("Dono"));
        assert_eq!(reversed.reason.as_deref(), Some("Lançado por engano"));
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OffsetGrainDebtBody {
    owner_id: Uuid,
    product_id: Uuid,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true)]
    from_harvest_id: Option<Uuid>,
    #[schema(minimum = 1, example = 6_000_000)]
    quantity: i64,
    #[schema(minimum = 1, example = 6_000_000)]
    expected_open_quantity: i64,
}

#[utoipa::path(
    post,
    path = "/grain-debts/offset",
    operation_id = "inventory_grain_debt_offset",
    tag = "inventory",
    security(("session" = [])),
    request_body(
        content = OffsetGrainDebtBody,
        description = "Pays part or all of one open grain debt with the partner's own grain of the same product in another harvest (\"Abater com o saldo\"): `from_harvest_id` null is \"Sem safra\"; `quantity` in grams, at most the debt and the source balance; `expected_open_quantity` is the open quantity the screen showed. Any other field answers 400"
    ),
    responses(
        (status = 201, description = "The offset, as a history entry: one `Correction` transfer of the same partner from `from_harvest_id` to `harvest_id`; no money and no company stock. Undone by the owner, by `POST /movements/{id}/reverse`", body = GrainDebtActionBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the company's owner, in person: a member, an integration key or an assistant connection gets `forbidden`", body = ErrorBody),
        (status = 404, description = "The partner, the product or a harvest (of the product's crop) is not in the company (`not_found`), or the balance is no longer below zero (`grain_debt_not_found`)", body = ErrorBody),
        (status = 409, description = "The open quantity is no longer `expected_open_quantity` (`grain_debt_changed`)", body = ErrorBody),
        (status = 422, description = "`invalid` (with `field`); `grain_debt_offset_not_grain`; `grain_debt_exceeded` (field `quantity`); `insufficient_stock` when the source balance is smaller than `quantity` (with `balance`); `period_closed`, with the month, when the current month is closed in the financeiro. Nothing is written", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn offset(
    State(usecases): InventoryState,
    actor: Actor,
    ApiJson(body): ApiJson<OffsetGrainDebtBody>,
) -> Response {
    let result = usecases
        .offset_grain_debt
        .handle(
            &actor,
            OffsetGrainDebtRequest {
                owner_id: body.owner_id,
                product_id: body.product_id,
                harvest_id: body.harvest_id,
                from_harvest_id: body.from_harvest_id,
                quantity: body.quantity,
                expected_open_quantity: body.expected_open_quantity,
            },
        )
        .await;
    let response = match result {
        Ok(response) => response,
        Err(UseCaseError::NotFound(GRAIN_DEBT)) => {
            return error_response(
                StatusCode::NOT_FOUND,
                "grain_debt_not_found",
                "Esta dívida já foi resolvida.",
            );
        }
        Err(other) => return other.into_response(),
    };
    match response.data.first() {
        Some(action) => (
            StatusCode::CREATED,
            Json(GrainDebtActionBody {
                data: GrainDebtHistoryEntryData::new(action, &response),
                negative_balances: Vec::new(),
            }),
        )
            .into_response(),
        None => UseCaseError::NotFound("grain_debt_action").into_response(),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WaiveGrainDebtBody {
    owner_id: Uuid,
    product_id: Uuid,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(minimum = 1, example = 300_000)]
    quantity: i64,
    #[schema(example = "Sobra pequena, acertada com o produtor")]
    reason: String,
    #[schema(minimum = 1, example = 300_000)]
    expected_open_quantity: i64,
}

#[utoipa::path(
    post,
    path = "/grain-debts/waive",
    operation_id = "inventory_grain_debt_waive",
    tag = "inventory",
    security(("session" = [])),
    request_body(
        content = WaiveGrainDebtBody,
        description = "Lets part or all of one open debt go with a reason (\"Não cobrar\"), of any product: the company's own stock takes the loss and no account is created. `quantity` in the product's smallest unit, at most the debt; `reason` has 10 to 200 characters once trimmed; `expected_open_quantity` is the open quantity the screen showed. Any other field answers 400"
    ),
    responses(
        (status = 201, description = "The waiver, as a history entry with its `reason` and the board price of the moment: one `debt_waived` transfer from the company's own stock to the partner. Undone by the owner, by `POST /grain-debts/waivers/{action_id}/reverse`", body = GrainDebtActionBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the company's owner, in person: a member, an integration key or an assistant connection gets `forbidden`", body = ErrorBody),
        (status = 404, description = "The partner, the product or the harvest (of the product's crop) is not in the company (`not_found`), or the balance is no longer below zero (`grain_debt_not_found`)", body = ErrorBody),
        (status = 409, description = "The open quantity is no longer `expected_open_quantity` (`grain_debt_changed`)", body = ErrorBody),
        (status = 422, description = "`invalid` (with `field`); `grain_debt_exceeded` (field `quantity`); `insufficient_stock` when the company's own stock is short of a product that isn't grain, or of a residue (with `balance`); `period_closed`, with the month, when the current month is closed in the financeiro. Nothing is written", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn waive(
    State(usecases): InventoryState,
    actor: Actor,
    ApiJson(body): ApiJson<WaiveGrainDebtBody>,
) -> Response {
    let result = usecases
        .waive_grain_debt
        .handle(
            &actor,
            WaiveGrainDebtRequest {
                owner_id: body.owner_id,
                product_id: body.product_id,
                harvest_id: body.harvest_id,
                quantity: body.quantity,
                reason: body.reason,
                expected_open_quantity: body.expected_open_quantity,
            },
        )
        .await;
    match result {
        Ok(response) => action_answer(
            StatusCode::CREATED,
            &response.data,
            response.negative_balance.as_slice(),
        ),
        Err(UseCaseError::NotFound(GRAIN_DEBT)) => error_response(
            StatusCode::NOT_FOUND,
            "grain_debt_not_found",
            "Esta dívida já foi resolvida.",
        ),
        Err(other) => other.into_response(),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReverseGrainDebtWaiverBody {
    #[schema(example = "Lançado na dívida errada")]
    reason: String,
}

#[utoipa::path(
    post,
    path = "/grain-debts/waivers/{action_id}/reverse",
    operation_id = "inventory_grain_debt_waive_reverse",
    tag = "inventory",
    security(("session" = [])),
    params(("action_id" = Uuid, Path, description = "The waiver's `action_id` in the history")),
    request_body = ReverseGrainDebtWaiverBody,
    responses(
        (status = 200, description = "The waiver, now with `reversed`: the grain is back in the company's own stock and the debt is open again", body = GrainDebtActionBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the company's owner, in person: a member, an integration key or an assistant connection gets `forbidden`", body = ErrorBody),
        (status = 404, description = "The company has no waiver with this id (`not_found`)", body = ErrorBody),
        (status = 409, description = "The waiver was undone at the same time (`conflict`); nothing was written", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason` (10 to 200 characters); `movement_not_reversible` when it is already undone; `period_closed`, with the month, when the waiver's month is closed in the financeiro. Nothing is written", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reverse_waiver(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(action_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ReverseGrainDebtWaiverBody>,
) -> Response {
    let result = usecases
        .reverse_grain_debt_waiver
        .handle(
            &actor,
            ReverseGrainDebtWaiverRequest {
                action_id,
                reason: body.reason,
            },
        )
        .await;
    match result {
        Ok(response) => action_answer(StatusCode::OK, &response, &[]),
        Err(error) => error.into_response(),
    }
}

fn action_answer(
    status: StatusCode,
    response: &GrainDebtHistoryResponse,
    negatives: &[NegativeBalance],
) -> Response {
    match response.data.first() {
        Some(action) => (
            status,
            Json(GrainDebtActionBody {
                data: GrainDebtHistoryEntryData::new(action, response),
                negative_balances: negative_balances_data(negatives, true),
            }),
        )
            .into_response(),
        None => UseCaseError::NotFound("grain_debt_action").into_response(),
    }
}
