use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::InventoryState;
use crate::application::usecases::Labels;
use crate::application::usecases::movement::accept_entry_reversal::{
    AcceptEntryReversalRequest, Blocker, EntryReversalPreview, EntryUse,
    PreviewEntryReversalRequest, UseKind, WHO_CAN_ACCEPT,
};

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryReversalUseKindData {
    Purchase,
    Withdrawal,
    Sale,
    Transfer,
    Loss,
    Adjustment,
}

impl From<UseKind> for EntryReversalUseKindData {
    fn from(kind: UseKind) -> Self {
        match kind {
            UseKind::Purchase => EntryReversalUseKindData::Purchase,
            UseKind::Withdrawal => EntryReversalUseKindData::Withdrawal,
            UseKind::Sale => EntryReversalUseKindData::Sale,
            UseKind::Transfer => EntryReversalUseKindData::Transfer,
            UseKind::Loss => EntryReversalUseKindData::Loss,
            UseKind::Adjustment => EntryReversalUseKindData::Adjustment,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EntryReversalUseData {
    movement_id: Uuid,
    kind: EntryReversalUseKindData,
    occurred_at: DateTime<Utc>,
    #[schema(example = 27_000_000)]
    quantity: i64,
    #[schema(example = "Compra de Milho, Ana")]
    description: String,
    /// Only of a `purchase`
    #[schema(required = true)]
    purchase_id: Option<Uuid>,
}

impl From<EntryUse> for EntryReversalUseData {
    fn from(taken: EntryUse) -> Self {
        Self {
            movement_id: taken.movement_id,
            kind: taken.kind.into(),
            occurred_at: taken.occurred_at,
            quantity: taken.quantity,
            description: taken.description,
            purchase_id: taken.purchase_id,
        }
    }
}

/// `insufficient_stock` is the company's own stock of a product other than grain, which can't go below zero
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryReversalBlockerKindData {
    NotPosted,
    ClosedMonth,
    ClosedHarvest,
    InsufficientStock,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EntryReversalBlockerData {
    kind: EntryReversalBlockerKindData,
    /// Only of a `closed_month`
    #[schema(required = true, example = "2026-10")]
    month: Option<String>,
    /// Only of a `closed_harvest`
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Milho 2026")]
    harvest_name: Option<String>,
}

impl EntryReversalBlockerData {
    fn new(blocker: Blocker, labels: &Labels) -> Self {
        let harvest_id = match blocker {
            Blocker::ClosedHarvest(id) => Some(id),
            _ => None,
        };
        Self {
            kind: match blocker {
                Blocker::NotPosted => EntryReversalBlockerKindData::NotPosted,
                Blocker::ClosedMonth(_) => EntryReversalBlockerKindData::ClosedMonth,
                Blocker::ClosedHarvest(_) => EntryReversalBlockerKindData::ClosedHarvest,
                Blocker::InsufficientStock => EntryReversalBlockerKindData::InsufficientStock,
            },
            month: match blocker {
                Blocker::ClosedMonth(month) => Some(month.format("%Y-%m").to_string()),
                _ => None,
            },
            harvest_id,
            harvest_name: harvest_id
                .and_then(|id| labels.harvest(id))
                .map(|harvest| harvest.name().to_string()),
        }
    }
}

/// Every quantity is in grams
#[derive(Debug, Serialize, ToSchema)]
pub struct EntryReversalPreviewData {
    /// The balance no longer has the whole entry, so undoing it needs the acceptance
    used: bool,
    own_stock: bool,
    /// `null` for the company's own stock
    #[schema(required = true, example = "Ana")]
    owner_name: Option<String>,
    #[schema(required = true, example = "Milho")]
    product_name: Option<String>,
    #[schema(required = true, example = "grain")]
    category: Option<String>,
    #[schema(required = true, example = "kilogram")]
    unit: Option<String>,
    /// Of the balance the grain is in now, also when the entry was moved; `null` without one
    #[schema(required = true, example = "Milho 2026")]
    harvest_name: Option<String>,
    #[schema(example = 30_000_000)]
    entry_quantity: i64,
    /// `null` without `stock_balance:read`
    #[schema(required = true, example = 3_000_000)]
    balance_now: Option<i64>,
    /// `null` without `stock_balance:read`
    #[schema(required = true, example = -27_000_000)]
    balance_after: Option<i64>,
    /// What took from that balance since, newest first; `null` without `movement:read`
    #[schema(required = true)]
    uses: Option<Vec<EntryReversalUseData>>,
    #[schema(required = true, example = 1)]
    uses_total: Option<i64>,
    /// The purchases of every page together
    #[schema(required = true, example = 27_000_000)]
    purchased_quantity: Option<i64>,
    /// The closed months first, then the closed harvests
    blockers: Vec<EntryReversalBlockerData>,
    can_accept: bool,
    /// The permissions it takes, all of them; an owner has them
    who_can: Vec<&'static str>,
    /// `null` when the caller can't accept
    #[schema(required = true)]
    preview_token: Option<String>,
}

impl EntryReversalPreviewData {
    fn new(preview: EntryReversalPreview, labels: &Labels) -> Self {
        let product = labels.product(preview.product_id);
        let (uses, uses_total, purchased_quantity) = match preview.uses {
            Some(uses) => (
                Some(uses.items.into_iter().map(Into::into).collect()),
                Some(uses.total),
                Some(uses.purchased),
            ),
            None => (None, None, None),
        };
        Self {
            used: preview.used,
            own_stock: preview.owner_id.is_none(),
            owner_name: preview
                .owner_id
                .and_then(|id| labels.partner(id))
                .map(str::to_string),
            product_name: product.map(|product| product.name().to_string()),
            category: product.map(|product| product.category().category().to_string()),
            unit: product.map(|product| product.unit().as_str().to_string()),
            harvest_name: preview
                .harvest_id
                .and_then(|id| labels.harvest(id))
                .map(|harvest| harvest.name().to_string()),
            entry_quantity: preview.entry_quantity,
            balance_now: preview.balance_now,
            balance_after: preview.balance_after,
            uses,
            uses_total,
            purchased_quantity,
            blockers: preview
                .blockers
                .into_iter()
                .map(|blocker| EntryReversalBlockerData::new(blocker, labels))
                .collect(),
            can_accept: preview.preview_token.is_some(),
            who_can: WHO_CAN_ACCEPT.to_vec(),
            preview_token: preview.preview_token,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EntryReversalPreviewBody {
    data: EntryReversalPreviewData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntryReversalPreviewQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AcceptEntryReversalBody {
    /// The one of the preview just shown
    preview_token: String,
}

#[utoipa::path(
    get,
    path = "/movements/{id}/reversal-preview",
    operation_id = "inventory_movement_reversal_preview",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The movement of a ticket's entry (the ticket's `stock_movement_id`)"),
        EntryReversalPreviewQuery
    ),
    responses(
        (status = 200, description = "What undoing the entry would do: the balance after it, below zero when its grain was used, what took from that balance since, and what forbids it. `page` and `per_page` go through `uses`. Nothing is written", body = EntryReversalPreviewBody),
        (status = 400, description = "Malformed id or query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No entry of a ticket with this id in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<EntryReversalPreviewQuery>,
) -> Result<Json<EntryReversalPreviewBody>, UseCaseError> {
    let response = usecases
        .accept_entry_reversal
        .preview(
            &actor,
            PreviewEntryReversalRequest {
                id,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(EntryReversalPreviewBody {
        data: EntryReversalPreviewData::new(response.data, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/movements/{id}/reversal-acceptance",
    operation_id = "inventory_movement_reversal_accept",
    tag = "inventory",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The movement of a ticket's entry (the ticket's `stock_movement_id`)")),
    request_body = AcceptEntryReversalBody,
    responses(
        (status = 204, description = "Accepted. Nothing is undone yet: for 10 minutes, `POST /tickets/{id}/revert` of the same person may leave the balance exactly as the preview showed. Asked again, it accepts again"),
        (status = 400, description = "Malformed id or body, an unknown body field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, `movement:create` or `stock_balance:read`, an integration key or an assistant connection (`forbidden`); or the ticket is linked to a nota, a contract or a bill, and the caller has no `linked_ticket:manage` (`forbidden`, its `message` says who may)", body = ErrorBody),
        (status = 404, description = "No entry of a ticket with this id in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The balance is not the one the preview showed (`balance_changed`); nothing was accepted, read the preview again", body = ErrorBody),
        (status = 422, description = "What the preview's `blockers` say, in the same order: `movement_not_reversible` (already undone), `period_closed` with `month`, `harvest_closing_in_force` with `harvest_id`, or `insufficient_stock` (the company's own stock of a product other than grain)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "What is linked to the ticket could not be read and nothing was accepted: try again (`links_unavailable`)", body = ErrorBody),
    )
)]
pub async fn accept(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<AcceptEntryReversalBody>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .accept_entry_reversal
        .handle(
            &actor,
            AcceptEntryReversalRequest {
                id,
                preview_token: body.preview_token,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
