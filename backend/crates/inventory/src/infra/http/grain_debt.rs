use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::InventoryState;
use crate::application::usecases::Labels;
use crate::application::usecases::grain_debt::history::{
    GrainDebtHistoryAction, GrainDebtHistoryRequest, GrainDebtHistoryResponse,
};
use crate::application::usecases::grain_debt::list::{GrainDebt, ListGrainDebtsRequest};
use crate::application::usecases::grain_debt::summary::GrainDebtSummaryRequest;
use crate::enterprise::entities::grain_debt_action::GrainDebtAction;
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;

fn product_name(labels: &Labels, id: Uuid) -> String {
    labels
        .product(id)
        .map(|product| product.name().to_string())
        .unwrap_or_default()
}

fn harvest_name(labels: &Labels, id: Option<Uuid>) -> Option<String> {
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
        (status = 200, description = "The open grain debts of the active company: each partner's balance below zero, of any product, per product and harvest (`harvest_id` null is \"Sem safra\"), ordered by `open_quantity` (grams, positive) from the largest, then by owner name. `is_residue` marks a product that is some grain's residue product; `owner_is_shareholder` a sócio. `actions` says what the caller may start on the row (the server still checks every write): `charge` for a grain that is not residue nor a sócio's debt, by the owner or a member with `movement:create`; `offset` for a grain that is not residue, by the same; `waive` only by the owner; all false for an integration key or an assistant connection", body = GrainDebtListBody),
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
        (status = 200, description = "One row per product of the active company with an open debt or a negative company-wide total, by product name, ignoring the list filters: `open_quantity` is the sum of the partners' balances below zero (grams, positive or 0) and `system_total_quantity` the signed sum of every balance of the product (the company's own and every partner's, every harvest)", body = GrainDebtSummaryBody),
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
        (status = 200, description = "The grain-debt actions of the active company, newest first, `from` and `to` included: a charge is `charged`, a waiver `waived` (with its `reason`), an offset `paid_with_grain` with `source` `offset`; the entries that covered a debt with a delivery or another movement are not listed yet, so `covered` answers none. `price_per_sack`, `value` (the charge's receivable in cents, rounded half up per 60 kg sack) and `title_id` (null until finance applies the charge) are null unless the caller is the owner or has `title:read`. `reference_price_per_sack` is the board price read when the action was registered; `reference_value` values a grain waiver at it (null without one); both are null unless the caller is the owner or has `board_price:read` or `title:read`. `reversed` is null until the action is reversed. `user_name`, `reason`, `reversed.by_name` and `reversed.reason` are null for an integration key: only people see them", body = GrainDebtHistoryBody),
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
    use std::collections::HashMap;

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
