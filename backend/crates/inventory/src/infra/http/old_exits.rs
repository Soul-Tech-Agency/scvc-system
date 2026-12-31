use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::Serialize;
use shared_kernel::http::ErrorBody;
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::grain_debt::{harvest_name, product_name};
use crate::application::usecases::Labels;
use crate::application::usecases::movement::old_exits::{ListOldExitsUseCase, ListedExit};
use crate::enterprise::old_exits::{BalanceChange, KeptReason};

#[derive(Debug, Serialize, ToSchema)]
pub struct OldExitPortionData {
    /// `null` for the grain sem safra
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Milho 2025")]
    harvest_name: Option<String>,
    #[schema(example = 18_000_000)]
    quantity: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OldExitData {
    ticket_id: Uuid,
    #[schema(example = "48101")]
    ticket_code: String,
    movement_id: Uuid,
    /// The exit's day in Brasília
    #[schema(example = "2026-10-02")]
    day: NaiveDate,
    product_id: Uuid,
    #[schema(example = "Milho")]
    product_name: String,
    /// `null` for the company's own grain
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true, example = "João")]
    owner_name: Option<String>,
    #[schema(example = 30_000_000)]
    quantity: i64,
    /// The harvest it left
    harvest_id: Uuid,
    #[schema(required = true, example = "Milho 2026")]
    harvest_name: Option<String>,
    /// Where it would leave, the first place first, with what would stay in its harvest; empty when no older place has the company's whole load
    would_leave: Vec<OldExitPortionData>,
}

impl OldExitData {
    fn new(line: &ListedExit, labels: &Labels) -> Self {
        let exit = &line.examined.exit;
        Self {
            ticket_id: exit.ticket_id,
            ticket_code: line.ticket_code.clone(),
            movement_id: exit.movement_id,
            day: exit.day,
            product_id: exit.product_id,
            product_name: product_name(labels, exit.product_id),
            owner_id: exit.owner_id,
            owner_name: owner_name(labels, exit.owner_id),
            quantity: exit.quantity,
            harvest_id: exit.harvest_id,
            harvest_name: harvest_name(labels, Some(exit.harvest_id)),
            would_leave: line
                .examined
                .portions
                .iter()
                .map(|portion| OldExitPortionData {
                    harvest_id: portion.harvest_id,
                    harvest_name: harvest_name(labels, portion.harvest_id),
                    quantity: portion.quantity,
                })
                .collect(),
        }
    }
}

fn owner_name(labels: &Labels, id: Option<Uuid>) -> Option<String> {
    id.and_then(|id| labels.partner(id)).map(str::to_string)
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OldExitKeptReasonData {
    StockWorking,
    HarvestFixed,
    Partial,
    Contract,
    ClosedHarvest,
    ClosedMonth,
}

impl From<KeptReason> for OldExitKeptReasonData {
    fn from(reason: KeptReason) -> Self {
        match reason {
            KeptReason::StockWorking => OldExitKeptReasonData::StockWorking,
            KeptReason::HarvestFixed => OldExitKeptReasonData::HarvestFixed,
            KeptReason::Partial { .. } => OldExitKeptReasonData::Partial,
            KeptReason::Contract => OldExitKeptReasonData::Contract,
            KeptReason::ClosedHarvest(_) => OldExitKeptReasonData::ClosedHarvest,
            KeptReason::ClosedMonth => OldExitKeptReasonData::ClosedMonth,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OldExitContractData {
    #[schema(required = true, example = "901/2026")]
    number: Option<String>,
    harvest_id: Uuid,
    #[schema(required = true, example = "Milho 2026")]
    harvest_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct KeptOldExitData {
    exit: OldExitData,
    reason: OldExitKeptReasonData,
    /// Only of a `partial`: the most of the load one older place has
    #[schema(required = true, example = 24_000_000)]
    fits: Option<i64>,
    /// Only of a `closed_harvest`
    #[schema(required = true)]
    closed_harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Milho 2025")]
    closed_harvest_name: Option<String>,
    /// Only of a `closed_month`
    #[schema(required = true, example = "2026-11")]
    closed_month: Option<String>,
    /// The contracts its sale delivers to, whatever the reason
    contracts: Vec<OldExitContractData>,
}

impl KeptOldExitData {
    fn new(line: &ListedExit, reason: KeptReason, labels: &Labels) -> Self {
        let closed_harvest_id = match reason {
            KeptReason::ClosedHarvest(id) => Some(id),
            _ => None,
        };
        Self {
            exit: OldExitData::new(line, labels),
            reason: reason.into(),
            fits: match reason {
                KeptReason::Partial { fits } => Some(fits),
                _ => None,
            },
            closed_harvest_id,
            closed_harvest_name: harvest_name(labels, closed_harvest_id),
            closed_month: (reason == KeptReason::ClosedMonth)
                .then(|| line.examined.exit.day.format("%Y-%m").to_string()),
            contracts: line
                .contracts
                .iter()
                .map(|contract| OldExitContractData {
                    number: contract.number.clone(),
                    harvest_id: contract.harvest_id,
                    harvest_name: harvest_name(labels, Some(contract.harvest_id)),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OldExitBalanceData {
    product_id: Uuid,
    #[schema(example = "Milho")]
    product_name: String,
    /// `null` for the company's own grain
    #[schema(required = true)]
    owner_id: Option<Uuid>,
    #[schema(required = true, example = "João")]
    owner_name: Option<String>,
    /// `null` for the grain sem safra
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Milho 2025")]
    harvest_name: Option<String>,
    #[schema(example = 18_000_000)]
    before: i64,
    #[schema(example = 0)]
    after: i64,
}

impl OldExitBalanceData {
    fn new(change: &BalanceChange, labels: &Labels) -> Self {
        Self {
            product_id: change.product_id,
            product_name: product_name(labels, change.product_id),
            owner_id: change.owner_id,
            owner_name: owner_name(labels, change.owner_id),
            harvest_id: change.harvest_id,
            harvest_name: harvest_name(labels, change.harvest_id),
            before: change.before,
            after: change.after,
        }
    }
}

/// Every quantity is in grams
#[derive(Debug, Serialize, ToSchema)]
pub struct OldExitsData {
    /// How many would change; `changes` has the 500 oldest
    #[schema(example = 2)]
    change_count: i64,
    changes: Vec<OldExitData>,
    /// Every balance that would differ with all of them changed, by product, the company's first, then each owner's from the oldest harvest
    balances: Vec<OldExitBalanceData>,
    /// How many would change but stay; `kept` has the 500 oldest
    #[schema(example = 2)]
    kept_count: i64,
    kept: Vec<KeptOldExitData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OldExitsBody {
    data: OldExitsData,
}

#[utoipa::path(
    get,
    path = "/movements/old-exits",
    operation_id = "inventory_movement_old_exits",
    tag = "inventory",
    security(("session" = [])),
    responses(
        (status = 200, description = "The exits of tickets that by today's rule, the oldest grain first, would have left a place that still has that grain, from the oldest, and the ones that would but stay, each with why. Counted again at each call; nothing is written. The grain a change would give back to the harvest it left isn't counted, so a call made after changing some may list others. A ticket whose harvest was chosen, an exit typed by hand and one undone are in neither; one corrected at the scale, which fixes on the ticket the harvest where it was, stays as `harvest_fixed`. Grain merchants only", body = OldExitsBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the company's owner, in person: a member, an integration key or an assistant connection gets `forbidden`", body = ErrorBody),
        (status = 404, description = "The active company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecase): State<Arc<ListOldExitsUseCase>>,
    actor: Actor,
) -> Result<Json<OldExitsBody>, UseCaseError> {
    let list = usecase.handle(&actor).await?.data;
    let labels = &list.labels;
    Ok(Json(OldExitsBody {
        data: OldExitsData {
            change_count: list.changes.total,
            changes: list
                .changes
                .items
                .iter()
                .map(|line| OldExitData::new(line, labels))
                .collect(),
            balances: list
                .balances
                .iter()
                .map(|change| OldExitBalanceData::new(change, labels))
                .collect(),
            kept_count: list.kept.total,
            kept: list
                .kept
                .items
                .iter()
                .filter_map(|line| {
                    let reason = line.examined.kept?;
                    Some(KeptOldExitData::new(line, reason, labels))
                })
                .collect(),
        },
    }))
}
