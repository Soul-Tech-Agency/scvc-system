use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, AssistantConfirmation, CallerKind, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::InventoryState;
use crate::application::repositories::traits::movement_repository::NegativeBalance;
use crate::application::usecases::Labels;
use crate::application::usecases::movement::get::GetMovementRequest;
use crate::application::usecases::movement::list::ListMovementsRequest;
use crate::application::usecases::movement::register::{
    CheckedBalance, CheckedMovements, MovementLineInput, RegisterMovementRequest,
};
use crate::application::usecases::movement::reverse::{ReversalScope, ReverseMovementRequest};
use crate::enterprise::entities::movement::{Movement, MovementLine};
use crate::enterprise::value_objects::movement::adjustment_direction::AdjustmentDirection;
use crate::enterprise::value_objects::movement::origin::OriginKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MovementOriginData {
    Manual,
    Ticket,
    Purchase,
    InputPurchase,
    HarvestClosing,
    FieldApplication,
    Reversal,
    GrainDebt,
    TicketResidue,
}

impl From<OriginKind> for MovementOriginData {
    fn from(kind: OriginKind) -> Self {
        match kind {
            OriginKind::Manual => MovementOriginData::Manual,
            OriginKind::Ticket => MovementOriginData::Ticket,
            OriginKind::Purchase => MovementOriginData::Purchase,
            OriginKind::InputPurchase => MovementOriginData::InputPurchase,
            OriginKind::HarvestClosing => MovementOriginData::HarvestClosing,
            OriginKind::FieldApplication => MovementOriginData::FieldApplication,
            OriginKind::Reversal => MovementOriginData::Reversal,
            OriginKind::GrainDebtAction => MovementOriginData::GrainDebt,
            OriginKind::TicketResidue => MovementOriginData::TicketResidue,
        }
    }
}

impl From<MovementOriginData> for OriginKind {
    fn from(origin: MovementOriginData) -> Self {
        match origin {
            MovementOriginData::Manual => OriginKind::Manual,
            MovementOriginData::Ticket => OriginKind::Ticket,
            MovementOriginData::Purchase => OriginKind::Purchase,
            MovementOriginData::InputPurchase => OriginKind::InputPurchase,
            MovementOriginData::HarvestClosing => OriginKind::HarvestClosing,
            MovementOriginData::FieldApplication => OriginKind::FieldApplication,
            MovementOriginData::Reversal => OriginKind::Reversal,
            MovementOriginData::GrainDebt => OriginKind::GrainDebtAction,
            MovementOriginData::TicketResidue => OriginKind::TicketResidue,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdjustmentDirectionData {
    Increase,
    Decrease,
}

impl From<AdjustmentDirectionData> for AdjustmentDirection {
    fn from(direction: AdjustmentDirectionData) -> Self {
        match direction {
            AdjustmentDirectionData::Increase => AdjustmentDirection::Increase,
            AdjustmentDirectionData::Decrease => AdjustmentDirection::Decrease,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MovementLineBody {
    #[serde(default)]
    company_id: Option<Uuid>,
    product_id: Uuid,
    #[serde(default)]
    owner_id: Option<Uuid>,
    #[serde(default)]
    harvest_id: Option<Uuid>,
    #[schema(minimum = 1, example = 1_200_000)]
    quantity: i64,
    #[serde(default)]
    #[schema(minimum = 0, example = 732_000)]
    cost: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterMovementBody {
    kind: MovementKind,
    #[serde(default)]
    transfer_purpose: Option<TransferPurpose>,
    #[serde(default)]
    direction: Option<AdjustmentDirectionData>,
    #[serde(default)]
    #[schema(example = "Abastecimento da colheitadeira")]
    reason: Option<String>,
    #[serde(default)]
    counterparty_id: Option<Uuid>,
    #[serde(default)]
    used_in_harvest_id: Option<Uuid>,
    #[serde(default)]
    occurred_at: Option<DateTime<Utc>>,
    lines: Vec<MovementLineBody>,
    #[serde(default)]
    confirm_negative_balance: Option<bool>,
    /// The price typed for a sale of grain by transfer, in cents per saca. Without it, the lousa in
    /// effect plus the markup of the finance settings.
    #[serde(default)]
    #[schema(minimum = 1, example = 6_500)]
    price_per_sack: Option<i64>,
    /// `true` for grain given from one partner to another without money: a `correction` between two
    /// partners, in the same harvest, with a `reason`.
    #[serde(default)]
    without_charge: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReversalScopeData {
    Receipt,
    Purchase,
}

impl From<ReversalScopeData> for ReversalScope {
    fn from(scope: ReversalScopeData) -> Self {
        match scope {
            ReversalScopeData::Receipt => ReversalScope::Receipt,
            ReversalScopeData::Purchase => ReversalScope::Purchase,
        }
    }
}

/// ADR 0032 D5: the optional body of `POST /movements/{id}/reverse`; no body,
/// an empty body and `{}` reverse as before, except a grain purchase, which needs `reason`.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReverseMovementBody {
    /// Optional. Trimmed; empty or blank is `null`. At most 10,000 characters, no control
    /// characters (line breaks included): otherwise 422 `invalid` on `reason`. Stored on the
    /// reversal and in the audit (personal field). Accepted on every reversal; required to undo a grain purchase.
    #[serde(default)]
    #[schema(example = "Saída lançada por engano; o uso vai pelas aplicações no talhão.")]
    reason: Option<String>,
    /// What the undo of an entry of an input purchase takes back, with a required `reason`:
    /// `receipt`, only what this entry's receipt brought; `purchase`, every entry still in the
    /// stock, as without `scope`.
    #[serde(default)]
    scope: Option<ReversalScopeData>,
    /// Only meaningful on a manual reversal, or on a purchase's: lets its partner lines and the
    /// company's own grain leave a balance below zero. Ignored for the company's other products
    /// (never below zero) and for the other reversals. Not honoured for an integration key or an
    /// assistant.
    #[serde(default)]
    confirm_negative_balance: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MovementLineData {
    #[schema(example = 1)]
    line: u8,
    company_id: Uuid,
    /// The other company's name, on the line of another company; `null` on the active company's
    /// lines and when that company was removed.
    #[schema(required = true, example = "Cerealista Filial")]
    company_name: Option<String>,
    /// `null` on the line of another company, like `owner_id` and `harvest_id`.
    #[schema(required = true)]
    product_id: Option<Uuid>,
    #[schema(required = true, example = "Diesel S10")]
    product_name: Option<String>,
    #[schema(required = true, example = "fuel")]
    category: Option<String>,
    #[schema(required = true, example = "diesel_s10")]
    subcategory: Option<String>,
    #[schema(required = true, example = "liter")]
    unit: Option<String>,
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true)]
    owner_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true)]
    harvest_name: Option<String>,
    #[schema(example = -1_200_000)]
    quantity: i64,
    #[schema(example = -732_000)]
    cost: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MovementData {
    id: Uuid,
    company_id: Uuid,
    kind: MovementKind,
    origin: MovementOriginData,
    #[schema(required = true)]
    origin_id: Option<Uuid>,
    #[schema(required = true)]
    transfer_purpose: Option<TransferPurpose>,
    #[schema(required = true)]
    reason: Option<String>,
    #[schema(required = true)]
    counterparty_id: Option<Uuid>,
    #[schema(required = true)]
    counterparty_name: Option<String>,
    #[schema(required = true)]
    used_in_harvest_id: Option<Uuid>,
    #[schema(required = true)]
    used_in_harvest_name: Option<String>,
    /// The receipt that brought an entry of an input purchase; `null` when the purchase entered at
    /// its register, on every other movement, and on one of another company.
    #[schema(required = true)]
    input_receipt_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    reversed_by_id: Option<Uuid>,
    lines: Vec<MovementLineData>,
}

fn line_data(
    number: u8,
    line: &MovementLine,
    labels: &Labels,
    company_id: Uuid,
) -> MovementLineData {
    let own = line.company_id() == company_id;
    let product_id = own.then(|| line.product_id());
    let owner_id = line.owner_id().filter(|_| own);
    let harvest_id = line.harvest_id().filter(|_| own);
    let product = product_id.and_then(|id| labels.product(id));
    MovementLineData {
        line: number,
        company_id: line.company_id(),
        company_name: labels.company(line.company_id()).map(str::to_string),
        product_id,
        product_name: product.map(|product| product.name().to_string()),
        category: product.map(|product| product.category().category().to_string()),
        subcategory: product
            .and_then(|product| product.category().subcategory())
            .map(str::to_string),
        unit: product.map(|product| product.unit().as_str().to_string()),
        owner_id,
        owner_name: owner_id
            .and_then(|id| labels.partner(id))
            .map(str::to_string),
        harvest_id,
        harvest_name: harvest_id
            .and_then(|id| labels.harvest(id))
            .map(|harvest| harvest.name().to_string()),
        quantity: line.quantity(),
        cost: line.cost().known().unwrap_or_default(),
    }
}

impl MovementData {
    fn new(movement: &Movement, labels: &Labels, company_id: Uuid) -> Self {
        let own = movement.company_id() == company_id;
        let counterparty_id = movement.counterparty_id().filter(|_| own);
        let used_in_harvest_id = movement.used_in_harvest_id().filter(|_| own);
        Self {
            id: movement.id(),
            company_id: movement.company_id(),
            kind: movement.kind(),
            origin: movement.origin().kind().into(),
            origin_id: movement.origin().id().filter(|_| own),
            transfer_purpose: movement.transfer_purpose(),
            reason: movement.reason().map(str::to_string),
            counterparty_id,
            counterparty_name: counterparty_id
                .and_then(|id| labels.partner(id))
                .map(str::to_string),
            used_in_harvest_id,
            used_in_harvest_name: used_in_harvest_id
                .and_then(|id| labels.harvest(id))
                .map(|harvest| harvest.name().to_string()),
            input_receipt_id: movement.input_receipt_id().filter(|_| own),
            occurred_at: movement.occurred_at(),
            created_at: movement.created_at(),
            reversed_by_id: movement.reversed_by_id().filter(|_| own),
            lines: (1..)
                .zip(movement.lines())
                .map(|(number, line)| line_data(number, line, labels, company_id))
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MovementBody {
    data: MovementData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NegativeBalanceData {
    product_id: Uuid,
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    /// The balance after the movement, in the product's smallest unit (below zero); `null` unless
    /// the caller is the owner or has `stock_balance:read`.
    #[schema(example = -1_500_000, required = true)]
    quantity: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RegisteredMovementBody {
    data: MovementData,
    negative_balances: Vec<NegativeBalanceData>,
}

fn request_of(body: RegisterMovementBody) -> RegisterMovementRequest {
    RegisterMovementRequest {
        retry: None,
        kind: body.kind,
        transfer_purpose: body.transfer_purpose,
        direction: body.direction.map(AdjustmentDirection::from),
        reason: body.reason,
        counterparty_id: body.counterparty_id,
        used_in_harvest_id: body.used_in_harvest_id,
        occurred_at: body.occurred_at,
        confirm_negative_balance: body.confirm_negative_balance.unwrap_or(false),
        price_per_sack: body.price_per_sack,
        without_charge: body.without_charge.unwrap_or(false),
        lines: body
            .lines
            .into_iter()
            .map(|line| MovementLineInput {
                company_id: line.company_id,
                product_id: line.product_id,
                owner_id: line.owner_id,
                harvest_id: line.harvest_id,
                quantity: line.quantity,
                cost: line.cost,
            })
            .collect(),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MovementBatchBody {
    /// 1 to 50 movements, each exactly the body of `POST /movements`.
    movements: Vec<RegisterMovementBody>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BatchNegativeBalanceData {
    /// The movement's position in the batch.
    #[schema(example = 1)]
    index: usize,
    product_id: Uuid,
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    /// The balance after the movement (below zero); `null` unless the caller is the owner or has
    /// `stock_balance:read`.
    #[schema(example = -1_500_000, required = true)]
    quantity: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RegisteredMovementsBody {
    data: Vec<MovementData>,
    negative_balances: Vec<BatchNegativeBalanceData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PreviewBalanceData {
    #[schema(example = 1)]
    index: usize,
    #[schema(example = 0)]
    line: usize,
    product_id: Uuid,
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(example = "kilogram")]
    unit: String,
    /// The balance before this line, after the earlier lines of the batch.
    #[schema(example = -97_418_530)]
    current: i64,
    #[schema(example = -145_734_150)]
    resulting: i64,
    /// Whether the movement needs `confirm_negative_balance`, which it did not carry.
    confirmation_required: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PreviewTakenData {
    #[schema(example = 0)]
    index: usize,
    #[schema(example = 0)]
    line: usize,
    product_id: Uuid,
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(example = "kilogram")]
    unit: String,
    /// The balance before this line, after the earlier lines of the batch on the same balance.
    #[schema(example = 500_000_000)]
    current: i64,
    #[schema(example = 451_684_380)]
    resulting: i64,
    /// `resulting` < 0.
    below_zero: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MovementBatchPreviewData {
    /// `false` for a caller without `stock_balance:read`: balance outcomes are hidden and
    /// `balances` and `negative_balances` are empty.
    balance_checked: bool,
    /// Every line that takes from a balance (a transfer origin, a decrease, an exit), ordered by
    /// `(index, line)` (ADR 0031 D5.1); empty when `balance_checked` is false.
    balances: Vec<PreviewTakenData>,
    /// The lines of `balances` that end below zero.
    negative_balances: Vec<PreviewBalanceData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MovementBatchPreviewBody {
    data: MovementBatchPreviewData,
}

impl From<CheckedMovements> for MovementBatchPreviewBody {
    fn from(checked: CheckedMovements) -> Self {
        Self {
            data: MovementBatchPreviewData {
                balance_checked: checked.balance_checked,
                balances: checked
                    .balances
                    .iter()
                    .map(|checked| PreviewTakenData {
                        index: checked.balance.index,
                        line: checked.balance.line,
                        product_id: checked.balance.product_id,
                        owner_id: checked.balance.owner_id,
                        harvest_id: checked.balance.harvest_id,
                        unit: checked.balance.unit.clone(),
                        current: checked.balance.current,
                        resulting: checked.balance.resulting,
                        below_zero: checked.below_zero(),
                    })
                    .collect(),
                negative_balances: checked
                    .balances
                    .into_iter()
                    .filter(CheckedBalance::below_zero)
                    .map(|checked| PreviewBalanceData {
                        index: checked.balance.index,
                        line: checked.balance.line,
                        product_id: checked.balance.product_id,
                        owner_id: checked.balance.owner_id,
                        harvest_id: checked.balance.harvest_id,
                        unit: checked.balance.unit,
                        current: checked.balance.current,
                        resulting: checked.balance.resulting,
                        confirmation_required: checked.confirmation_required,
                    })
                    .collect(),
            },
        }
    }
}

pub(super) fn negative_balances_data(
    negatives: &[NegativeBalance],
    shows_balances: bool,
) -> Vec<NegativeBalanceData> {
    negatives
        .iter()
        .map(|negative| NegativeBalanceData {
            product_id: negative.product_id,
            owner_id: negative.owner_id,
            harvest_id: negative.harvest_id,
            quantity: shows_balances.then_some(negative.quantity),
        })
        .collect()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MovementListBody {
    data: Vec<MovementData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MovementListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    product_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    company_stock: Option<bool>,
    harvest_id: Option<Uuid>,
    without_harvest: Option<bool>,
    kind: Option<MovementKind>,
    used_in_harvest_id: Option<Uuid>,
    origin: Option<MovementOriginData>,
    origin_id: Option<Uuid>,
    #[param(example = "2026-10-01T00:00:00-03:00")]
    from: Option<DateTime<Utc>>,
    #[param(example = "2026-10-31T23:59:59-03:00")]
    to: Option<DateTime<Utc>>,
}

#[utoipa::path(
    post,
    path = "/movements",
    operation_id = "inventory_movement_register",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per movement, sent again with every retry of the same request. For 7 days, the same key and body answer the movement the first request saved, and save nothing")),
    request_body(
        content = RegisterMovementBody,
        description = "One movement of kind `entry`, `exit`, `transfer`, `adjustment`, or `loss` (never `reversal`). `lines` holds one line, or two for a transfer (the origin, then the destination). Each `quantity` is positive, in the product's smallest unit (grams, milliliters, or units): the kind and, for an adjustment, `direction` give the sign. `cost`, in cents, is typed only on an entry or an increase of a product outside grain (0 is valid); the system computes it everywhere else. The origin line is always in the active company; a destination line with another `company_id` is a transfer between companies of the same owner, without `transfer_purpose`, and only for a user with `stock_entry_exit:create` in both companies. `transfer_purpose` is `correction` or `sale` (a `purchase` only comes from finance). `occurred_at` defaults to now and cannot be in the future. An `exit`, a `transfer` with purpose `correction` (its origin line), or an `adjustment` with direction `decrease` that would leave a partner's balance (any product) below zero needs `confirm_negative_balance: true` (the balance then goes negative); an integration key or an assistant connection cannot confirm it on a correction or a decrease (the assistant confirms those through its stock batch). The company's own grain needs it too, and on a `loss` or a `sale` as well; only a person confirms that. `price_per_sack` is only for a `sale` of grain, needs `sale:update`, and prices the sale in place of the lousa plus the markup. `stock_entry_exit:create` allows entries, exits, sales and transfers between companies; an `adjustment`, a `loss` and a `correction` need `movement:create`, which includes it, and a `correction` between a partner and the company's own stock is only for the owner, with a `reason`"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the movement the first request saved, with `negative_balances` empty; nothing is saved", body = RegisteredMovementBody),
        (status = 201, description = "The movement with its lines, their costs, and the names of what they move; `negative_balances` lists the balances it left below zero (a partner's, or the company's own grain), empty when none; each `quantity` is the balance after the movement, in the product's smallest unit (grams, milliliters, or units), for the owner or a member with `stock_balance:read`, and `null` otherwise (the entry still says that the balance went below zero)", body = RegisteredMovementBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `stock_entry_exit:create` here or in the destination company, an adjustment, a loss or a correction without `movement:create`, a correction between a partner and the company by someone who is not the owner, a destination company that does not exist, a transfer between companies by an integration key, `price_per_sack` without `sale:update`, or a movement other than a sale that adds to a partner's balance below zero by someone who is not the owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A product, harvest, or partner does not exist there (`not_found`)", body = ErrorBody),
        (status = 409, description = "The movement was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A balance would go negative where that is not allowed (`insufficient_stock`: the company's products other than grain, its grain in a transfer between companies or for an integration key or an assistant connection, or a partner's loss), an exit, a correction, or a decrease beyond the balance of a partner or of the company's own grain, or a loss or a `sale` beyond the company's own grain, without `confirm_negative_balance: true` (`negative_balance_unconfirmed`); both carry `error.balance` with the balance key and, for the owner or a member with `stock_balance:read`, its `current` and `resulting` quantities (otherwise null), the companies have different owners (`companies_not_same_owner`), a partner's grain withdrawn from a harvest with a closing in force (`harvest_closing_in_force`, with `error.harvest_id`; reopen it first), `application_required` (in a Farm, a manual exit of the company's own `agrochemical` or `fertilizer` stock without a buyer, or an exit or loss with `used_in_harvest_id`: record the field application instead), or invalid data (`invalid`, with `field`, such as `lines.0.quantity`, `transfer_purpose`, or `reason`); the `Idempotency-Key` already saved a movement with another body (`idempotency_key_reused`), or that movement was reversed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): InventoryState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterMovementBody>,
) -> Result<(StatusCode, Json<RegisteredMovementBody>), UseCaseError> {
    let response = usecases
        .register_movement
        .handle(
            &actor,
            RegisterMovementRequest {
                retry,
                ..request_of(body)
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
        Json(RegisteredMovementBody {
            data: MovementData::new(&response.data, &response.labels, actor.company_id()),
            negative_balances: negative_balances_data(
                &response.negative_balances,
                response.shows_balances,
            ),
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/movements/batch",
    operation_id = "inventory_movement_batch_register",
    tag = "inventory",
    security(("session" = [])),
    request_body(
        content = MovementBatchBody,
        description = "1 to 50 movements, each exactly the body of `POST /movements` (with its own `confirm_negative_balance`), registered in one database transaction, all or nothing. Session users and assistant connections only; an assistant applies it with its confirmation token, so each item's flag is the one its preview set. Each lock wait is bounded and the request has a deadline"
    ),
    responses(
        (status = 201, description = "Every movement registered, in item order; `negative_balances` lists the balances they left below zero, each with the movement's `index` (quantities as on `POST /movements`)", body = RegisteredMovementsBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `stock_entry_exit:create`, an item refused as on `POST /movements`, an item with `price_per_sack` without `sale:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A product, harvest, or partner does not exist there (`not_found`, with `index`)", body = ErrorBody),
        (status = 409, description = "Another operation holds these balances (`contention`: a lock not obtained in time, a deadlock, or the request deadline); nothing was written, try again", body = ErrorBody),
        (status = 422, description = "The first refused item's error of `POST /movements`, with `index` (`insufficient_stock` and `negative_balance_unconfirmed` also with `balance`), or 0 or more than 50 movements (`invalid`, field `movements`); nothing was written", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register_batch(
    State(usecases): InventoryState,
    actor: Actor,
    confirmation: Option<Extension<AssistantConfirmation>>,
    ApiJson(body): ApiJson<MovementBatchBody>,
) -> Result<(StatusCode, Json<RegisteredMovementsBody>), UseCaseError> {
    let response = usecases
        .register_movement
        .handle_batch(
            &actor,
            body.movements.into_iter().map(request_of).collect(),
            confirmation.map(|Extension(AssistantConfirmation(id))| id),
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(RegisteredMovementsBody {
            data: response
                .data
                .iter()
                .map(|movement| MovementData::new(movement, &response.labels, actor.company_id()))
                .collect(),
            negative_balances: response
                .negative_balances
                .iter()
                .map(|(index, negative)| BatchNegativeBalanceData {
                    index: *index,
                    product_id: negative.product_id,
                    owner_id: negative.owner_id,
                    harvest_id: negative.harvest_id,
                    quantity: response.shows_balances.then_some(negative.quantity),
                })
                .collect(),
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/movements/batch/preview",
    operation_id = "inventory_movement_batch_preview",
    tag = "inventory",
    security(("session" = [])),
    request_body(
        content = MovementBatchBody,
        description = "The body of `POST /movements/batch`. It runs exactly that write (the same checks, transaction and locks) with each line that may go below zero on a confirmation taken as confirmed, then rolls it back: it writes nothing"
    ),
    responses(
        (status = 200, description = "The batch would be written; `balances` lists every line that takes from a balance (a transfer origin, a decrease, an exit), ordered by `(index, line)`, with `current` (the balance before this line, after the earlier lines of the batch on the same balance), `resulting` and `below_zero` (ADR 0031 D5.1); `negative_balances` lists the ones it would leave below zero, with `current`, `resulting`, and `confirmation_required` when the item did not carry `confirm_negative_balance`. For a caller without `stock_balance:read`, `balance_checked` is false, `balances` and `negative_balances` are empty, and no balance refusal is reported (every other check still runs)", body = MovementBatchPreviewBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `stock_entry_exit:create`, an item refused as on `POST /movements`, an item with `price_per_sack` without `sale:update`, a read-only assistant connection, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A product, harvest, or partner does not exist there (`not_found`, with `index`)", body = ErrorBody),
        (status = 409, description = "Another operation holds these balances (`contention`); nothing was written", body = ErrorBody),
        (status = 422, description = "What the write would answer, with `index`: `insufficient_stock` with `balance` (what never goes below zero, such as the company's products other than grain, and its grain for an assistant connection), `harvest_closing_in_force`, `application_required` (in a Farm, a manual exit of the company's own `agrochemical` or `fertilizer` stock without a buyer, or an exit or loss with `used_in_harvest_id`: record the field application instead), `invalid` (for example a `reason` over 200 characters), or 0 or more than 50 movements", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview_batch(
    State(usecases): InventoryState,
    actor: Actor,
    ApiJson(body): ApiJson<MovementBatchBody>,
) -> Result<Json<MovementBatchPreviewBody>, UseCaseError> {
    let checked = usecases
        .register_movement
        .check_batch(&actor, body.movements.into_iter().map(request_of).collect())
        .await?;
    Ok(Json(checked.into()))
}

#[utoipa::path(
    get,
    path = "/movements",
    operation_id = "inventory_movement_list",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(MovementListQuery),
    responses(
        (status = 200, description = "The movements with a line in the active company (a transfer between companies shows in both), newest registered first, with their lines. `product_id`, `owner_id` or `company_stock=true` (the company's own stock), and `harvest_id` or `without_harvest=true` match one same line of the active company. `from` and `to` are ISO 8601 times with an offset (`+` encoded as `%2B`) on `occurred_at`, both included. `origin_id` needs `origin`. On the line of another company, `product_id`, `owner_id`, `harvest_id` and the names are `null` and `company_name` is that company's name", body = MovementListBody),
        (status = 400, description = "Malformed query, such as a time without its offset or an unknown kind (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `movement:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, period (`to` before `from`), or filters that exclude each other (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<MovementListQuery>,
) -> Result<Json<MovementListBody>, UseCaseError> {
    let response = usecases
        .list_movements
        .handle(
            &actor,
            ListMovementsRequest {
                page: query.page,
                per_page: query.per_page,
                product_id: query.product_id,
                owner_id: query.owner_id,
                company_stock: query.company_stock.unwrap_or(false),
                harvest_id: query.harvest_id,
                without_harvest: query.without_harvest.unwrap_or(false),
                kind: query.kind,
                used_in_harvest_id: query.used_in_harvest_id,
                origin: query.origin.map(OriginKind::from),
                origin_id: query.origin_id,
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(MovementListBody {
        data: response
            .data
            .iter()
            .map(|movement| MovementData::new(movement, &response.labels, actor.company_id()))
            .collect(),
        meta: response.meta,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StockChangeData {
    movement_id: Uuid,
    /// `loss`, `adjustment` or `transfer` (a correction)
    kind: MovementKind,
    /// Grain given from one partner to another without money
    without_charge: bool,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    /// Personal field
    #[schema(required = true)]
    reason: Option<String>,
    /// Null for an integration key and for who left the company
    #[schema(required = true)]
    registered_by_name: Option<String>,
    /// Registered by an integration key
    by_integration: bool,
    registered_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StockChangeListBody {
    /// Newest first
    data: Vec<StockChangeData>,
    /// How many there are in the period, shown here or not
    #[schema(example = 23)]
    total: i64,
}

#[utoipa::path(
    get,
    path = "/movements/changes",
    operation_id = "inventory_stock_change_list",
    tag = "inventory",
    security(("session" = [])),
    responses(
        (status = 200, description = "The losses, adjustments and corrections someone else registered by hand in the last 7 days, at most the 20 newest, and how many there are. Not paged", body = StockChangeListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner, signed in (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The audit could not be read (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn changes(
    State(usecases): InventoryState,
    actor: Actor,
) -> Result<Json<StockChangeListBody>, UseCaseError> {
    let response = usecases.list_stock_changes.handle(&actor).await?;
    Ok(Json(StockChangeListBody {
        data: response
            .data
            .into_iter()
            .map(|named| StockChangeData {
                movement_id: named.change.movement_id,
                kind: named.change.kind,
                without_charge: named.change.without_charge,
                product_name: named.product_name,
                reason: named.change.reason,
                registered_by_name: named.registered_by_name,
                by_integration: matches!(named.change.registered_by, CallerKind::Integration(_)),
                registered_at: named.change.registered_at,
            })
            .collect(),
        total: response.total,
    }))
}

#[utoipa::path(
    get,
    path = "/movements/{id}",
    operation_id = "inventory_movement_get",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The movement's id")),
    responses(
        (status = 200, description = "The movement with its lines; `reversed_by_id` is the reversal that undid it, and a reversal's `origin_id` is the movement it undid. On the line of another company (a transfer between companies), `product_id`, `owner_id`, `harvest_id` and the names are `null` and `company_name` is that company's name", body = MovementBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `movement:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No movement with a line in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<MovementBody>, UseCaseError> {
    let response = usecases
        .get_movement
        .handle(&actor, GetMovementRequest { id })
        .await?;
    Ok(Json(MovementBody {
        data: MovementData::new(&response.data, &response.labels, actor.company_id()),
    }))
}

#[utoipa::path(
    post,
    path = "/movements/{id}/reverse",
    operation_id = "inventory_movement_reverse",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The movement's id")),
    request_body(
        content = Option<ReverseMovementBody>,
        description = "Optional (ADR 0032 D5): no body, an empty body (with or without `Content-Type`) and `{}` reverse as before; a non-empty body needs `Content-Type: application/json`, otherwise 400 `bad_request`"
    ),
    responses(
        (status = 200, description = "The movement, now with `reversed_by_id`. The reversal mirrors it (origin `reversal`; the same product, owner, line `harvest_id`, quantity, line cost and `occurred_at`, opposite sign); the original never changes. Reversible: a `purchase` or `sale` transfer, an entry of an input purchase (every entry of the purchase still in the stock together, or only those of its receipt with `scope` `receipt`), and (ADR 0032) a manual exit, loss or adjustment. A manual entry, a manual transfer, a reversal and the origins `ticket`, `field_application` and `harvest_closing` are not. `negative_balances` lists every balance the reversal left below zero (a partner's, or the company's own grain), which only a confirmed reversal can do (empty otherwise), with `quantity` null without `stock_balance:read`, as on `POST /movements`", body = RegisteredMovementBody),
        (status = 400, description = "Malformed id or body, an unknown body field, or a non-empty body without `Content-Type: application/json` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `movement:create` (`forbidden`), or an assistant connection that asks for one receipt", body = ErrorBody),
        (status = 404, description = "No movement with a line in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The movement was reversed at the same time, or an account of what it undoes changed since it was checked (`conflict`), or a receipt of the input purchase it undoes whole hasn't entered the stock yet (`input_purchase_awaiting_stock`); nothing was written, ask again", body = ErrorBody),
        (status = 422, description = "`grain_debt_charge_reversal_unavailable` for a grain-debt charge (not reversible yet, nothing written); `input_receipt_reversal_unavailable` for `scope` `receipt` while the financeiro keeps no receipts (nothing written); `period_closed`, with the month, when the original's month is closed in the financeiro (nothing written; an owner reopens it first); `movement_not_reversible` with `error.reason` (`already_reversed`, `is_reversal` or `not_reversible`); `harvest_closing_in_force` with `error.harvest_id` (manual reversals and purchases: a closing in force, partial included, on the original's `used_in_harvest_id` or a line's `harvest_id`); `exit_covers_ticket`, with `ticket_id` and `scale_code` in `error.details` (a manual exit that covers a ticket marked \"Não lançar\"; undo the mark first); `title_has_settlements` when the purchase, input purchase, sale or withdrawal it undoes still has a payment, receipt or other baixa (reverse it first), with the account's name in the message and `title_id` and `title_kind` (`payable` or `receivable`) in `error.details` for who has `title:read`; `sale_invoiced` while the sale it undoes has an NF-e of the system authorized or in processing (cancel it first), with `invoice_id` and `invoice_number` in `error.details` for who has `invoice:read`; `negative_balance_unconfirmed` with `error.balance` (a manual reversal taking a partner's balance or the company's own grain below zero, or a purchase's taking the company's grain, without `confirm_negative_balance`); `insufficient_stock` (with `error.balance` on a manual reversal of the company's other products, flag or not; as today on the other reversals); `invalid` on `reason` (`scope` without one included, and a grain purchase without one), on `scope` (another kind of movement, or `receipt` on an entry without one), or with `field` `lines.<index>.quantity` when a balance would pass the largest quantity or value it holds", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reverse(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<ReverseMovementBody>>,
) -> Result<Json<RegisteredMovementBody>, UseCaseError> {
    let ReverseMovementBody {
        reason,
        scope,
        confirm_negative_balance,
    } = body.map(|ApiJson(body)| body).unwrap_or_default();
    let response = usecases
        .reverse_movement
        .handle(
            &actor,
            ReverseMovementRequest {
                id,
                scope: scope.map(ReversalScope::from),
                reason,
                confirm_negative_balance,
            },
        )
        .await?;
    Ok(Json(RegisteredMovementBody {
        data: MovementData::new(&response.data, &response.labels, actor.company_id()),
        negative_balances: negative_balances_data(
            &response.negative_balances,
            response.shows_balances,
        ),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::movement::MovementDraft;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;

    #[test]
    fn a_movement_of_another_company_carries_none_of_its_record_ids() {
        let (company_id, other) = (Uuid::now_v7(), Uuid::now_v7());
        let hidden: [Uuid; 8] = std::array::from_fn(|_| Uuid::now_v7());
        let [
            ticket,
            buyer,
            used_in,
            reversal,
            product,
            owner,
            harvest,
            receipt,
        ] = hidden;
        let mut movement = Movement::new(MovementDraft {
            company_id: other,
            kind: MovementKind::Exit,
            origin: MovementOrigin::Ticket(ticket),
            transfer_purpose: None,
            reason: None,
            counterparty_id: Some(buyer),
            used_in_harvest_id: Some(used_in),
            occurred_at: Utc::now(),
            lines: vec![MovementLine::new(
                other,
                product,
                Some(owner),
                Some(harvest),
                -10,
                LineCost::Known(-5),
            )],
        })
        .unwrap()
        .with_input_receipt(Some(receipt));
        movement.mark_reversed_by(reversal);
        let shown = |company_id| {
            serde_json::to_string(&MovementData::new(
                &movement,
                &Labels::default(),
                company_id,
            ))
            .unwrap()
        };

        let (own, foreign) = (shown(other), shown(company_id));

        for id in hidden {
            assert!(own.contains(&id.to_string()), "{own}");
            assert!(!foreign.contains(&id.to_string()), "{foreign}");
        }
        assert!(foreign.contains(&other.to_string()));
    }

    #[test]
    fn the_register_body_reads_the_lines_and_the_optional_fields() {
        let product_id = Uuid::now_v7();
        let body: RegisterMovementBody = serde_json::from_value(serde_json::json!({
            "kind": "adjustment",
            "direction": "decrease",
            "reason": "Contagem",
            "lines": [{ "product_id": product_id, "quantity": 250 }]
        }))
        .unwrap();

        assert_eq!(body.kind, MovementKind::Adjustment);
        assert_eq!(body.direction, Some(AdjustmentDirectionData::Decrease));
        assert_eq!(body.lines[0].product_id, product_id);
        assert_eq!(body.lines[0].cost, None);
        assert_eq!(body.occurred_at, None);
    }

    #[test]
    fn the_list_query_reads_the_origin_and_the_company_stock() {
        let query: MovementListQuery = serde_urlencoded_like(&[
            ("origin", "input_purchase"),
            ("company_stock", "true"),
            ("kind", "exit"),
        ]);

        assert_eq!(query.origin, Some(MovementOriginData::InputPurchase));
        assert_eq!(query.company_stock, Some(true));
        assert_eq!(query.kind, Some(MovementKind::Exit));
    }

    fn serde_urlencoded_like(pairs: &[(&str, &str)]) -> MovementListQuery {
        let query = pairs
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("&");
        let uri: axum::http::Uri = format!("/movements?{query}").parse().unwrap();
        axum::extract::Query::<MovementListQuery>::try_from_uri(&uri)
            .unwrap()
            .0
    }
}
