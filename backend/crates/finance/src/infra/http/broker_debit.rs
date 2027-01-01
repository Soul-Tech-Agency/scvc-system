use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::repositories::traits::commission_repository::BrokerDebitLine;
use crate::application::usecases::Labels;
use crate::application::usecases::broker_debit::confirm::{
    ConfirmBrokerDebitRequest, ConfirmBrokerDebitUseCase,
};
use crate::application::usecases::broker_debit::decline::{
    DeclineBrokerDebitRequest, DeclineBrokerDebitUseCase,
};
use crate::application::usecases::broker_debit::get::{
    GetBrokerDebitRequest, GetBrokerDebitResponse, GetBrokerDebitUseCase,
};
use crate::application::usecases::broker_debit::list::{
    ListBrokerDebitsRequest, ListBrokerDebitsUseCase,
};
use crate::enterprise::entities::broker_debit::BrokerDebitEvent;
use crate::enterprise::value_objects::broker_debit::BrokerDebitEventKind;

#[derive(Debug, Serialize, ToSchema)]
pub struct BrokerDebitChangeData {
    /// `reduced`, `canceled` or `to_check`
    #[schema(example = "reduced")]
    kind: String,
    /// `payment_undone` or `load_back`
    #[schema(example = "payment_undone")]
    cause: String,
    #[schema(example = 4_000)]
    amount_before: i64,
    #[schema(example = 3_000)]
    amount_after: i64,
    at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BrokerDebitData {
    /// The `origin_id` of its receivable
    id: Uuid,
    version: i64,
    /// `waiting`, `confirmed`, `declined` or `canceled`
    #[schema(example = "waiting")]
    status: String,
    broker_id: Uuid,
    /// `null` when the broker was removed: it can only be declined
    #[schema(required = true, example = "João")]
    broker_name: Option<String>,
    contract_id: Uuid,
    #[schema(required = true, example = "004/2026")]
    contract_number: Option<String>,
    #[schema(required = true, example = "sale")]
    contract_kind: Option<String>,
    #[schema(required = true, example = "Empresa B")]
    contract_partner_name: Option<String>,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    sale_id: Uuid,
    sold_on: NaiveDate,
    /// Grams of the load, only what was under this contract
    #[schema(example = 30_000_000)]
    quantity: i64,
    undone_on: NaiveDate,
    /// `ticket_reversed`, `sale_canceled`, `allocation_ended`, `fixation_released` or `not_charged`
    #[schema(example = "sale_canceled")]
    undone_reason: String,
    /// Cents of the load's commission, before it was undone
    #[schema(example = 5_000)]
    commission_amount: i64,
    /// Cents of that commission already paid to him when the load was undone
    #[schema(example = 4_000)]
    proposed_amount: i64,
    /// Cents he has to give back now; 0 once it left by itself
    #[schema(example = 3_000)]
    amount: i64,
    /// The last change the system made by itself
    #[schema(required = true)]
    last_change: Option<BrokerDebitChangeData>,
    #[schema(required = true)]
    decided_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    decided_by_name: Option<String>,
    /// `null` too for a caller who may not read reasons
    #[schema(required = true)]
    decline_reason: Option<String>,
    /// Its receivable; `null` until it is confirmed
    #[schema(required = true)]
    title_id: Option<Uuid>,
    /// Cents of its receivable, as it is now
    #[schema(required = true, example = 3_000)]
    title_amount: Option<i64>,
    #[schema(required = true, example = 3_000)]
    title_open_amount: Option<i64>,
}

/// Each change with what the debit was worth before it.
fn changes(debit: &BrokerDebitLine) -> impl DoubleEndedIterator<Item = (i64, &BrokerDebitEvent)> {
    debit.events.iter().enumerate().map(move |(index, event)| {
        let before = index
            .checked_sub(1)
            .map_or(debit.proposed_amount, |last| debit.events[last].amount);
        (before, event)
    })
}

impl BrokerDebitData {
    fn new(debit: &BrokerDebitLine, labels: &Labels) -> Self {
        let contract = labels.contract(debit.contract_id);
        let title = labels.title_of(debit.proposal_id);
        let last = debit.events.last();
        let decision = debit
            .events
            .iter()
            .rfind(|event| {
                matches!(
                    event.kind,
                    BrokerDebitEventKind::Confirmed
                        | BrokerDebitEventKind::Declined
                        | BrokerDebitEventKind::Reopened
                )
            })
            .filter(|event| event.kind != BrokerDebitEventKind::Reopened);
        Self {
            id: debit.proposal_id,
            version: last.map_or(0, |event| i64::from(event.seq)) + 1,
            status: debit.status.as_str().to_string(),
            broker_id: debit.broker_id,
            broker_name: labels.partner(debit.broker_id).map(str::to_string),
            contract_id: debit.contract_id,
            contract_number: contract
                .and_then(|contract| contract.number())
                .map(|number| number.as_str().to_string()),
            contract_kind: contract.map(|contract| contract.kind().as_str().to_string()),
            contract_partner_name: contract
                .and_then(|contract| labels.partner(contract.partner_id()))
                .map(str::to_string),
            product_name: contract
                .and_then(|contract| labels.product(contract.product_id()))
                .map(|product| product.name.clone()),
            harvest_name: contract
                .and_then(|contract| labels.harvest(contract.harvest_id()))
                .map(str::to_string),
            sale_id: debit.sale_id,
            sold_on: debit.sold_on,
            quantity: debit.quantity,
            undone_on: debit.undone_on,
            undone_reason: debit.undone_reason.as_str().to_string(),
            commission_amount: debit.commission_amount,
            proposed_amount: debit.proposed_amount,
            amount: last.map_or(debit.proposed_amount, |event| event.amount),
            last_change: changes(debit).rev().find_map(|(amount_before, event)| {
                Some(BrokerDebitChangeData {
                    kind: event.kind.as_str().to_string(),
                    cause: event.cause?.as_str().to_string(),
                    amount_before,
                    amount_after: event.amount,
                    at: event.created_at,
                })
            }),
            decided_at: decision.map(|event| event.created_at),
            decided_by_name: decision
                .and_then(|event| event.created_by)
                .and_then(|id| labels.member(id))
                .map(str::to_string),
            decline_reason: decision.and_then(|event| event.reason.clone()),
            title_id: title.map(|title| title.id()),
            title_amount: title.map(|title| title.amount()),
            title_open_amount: title.map(|title| title.open_amount()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BrokerDebitEventData {
    /// `proposed`, `reduced`, `canceled`, `to_check`, `confirmed` or `declined`
    #[schema(example = "proposed")]
    kind: String,
    /// `payment_undone` or `load_back`, only of what the system changed
    #[schema(required = true)]
    cause: Option<String>,
    #[schema(example = 0)]
    amount_before: i64,
    #[schema(example = 4_000)]
    amount_after: i64,
    /// `null` when the system did it
    #[schema(required = true)]
    by_name: Option<String>,
    at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BrokerDebitDetailData {
    #[serde(flatten)]
    debit: BrokerDebitData,
    /// Everything that happened to it, oldest first
    events: Vec<BrokerDebitEventData>,
}

impl BrokerDebitDetailData {
    fn new(debit: &BrokerDebitLine, labels: &Labels) -> Self {
        let proposed = BrokerDebitEventData {
            kind: "proposed".to_string(),
            cause: None,
            amount_before: 0,
            amount_after: debit.proposed_amount,
            by_name: None,
            at: debit.created_at,
        };
        let changed = changes(debit).map(|(amount_before, event)| BrokerDebitEventData {
            kind: event.kind.as_str().to_string(),
            cause: event.cause.map(|cause| cause.as_str().to_string()),
            amount_before,
            amount_after: event.amount,
            by_name: event
                .created_by
                .and_then(|id| labels.member(id))
                .map(str::to_string),
            at: event.created_at,
        });
        Self {
            debit: BrokerDebitData::new(debit, labels),
            events: std::iter::once(proposed).chain(changed).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BrokerDebitBody {
    data: BrokerDebitDetailData,
}

impl From<GetBrokerDebitResponse> for BrokerDebitBody {
    fn from(response: GetBrokerDebitResponse) -> Self {
        Self {
            data: BrokerDebitDetailData::new(&response.data, &response.labels),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmBrokerDebitBody {
    /// The proposal's current one
    version: i64,
    /// Not before today (Brasília)
    #[schema(required = true, value_type = NaiveDate, example = "2026-04-10")]
    due_on: Option<NaiveDate>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DeclineBrokerDebitBody {
    /// The proposal's current one
    version: i64,
    /// 10 to 200 characters after trimming, no control character (personal data)
    #[schema(example = "Combinado com o corretor")]
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BrokerDebitListBody {
    data: Vec<BrokerDebitData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BrokerDebitListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    /// `waiting`, `confirmed`, `declined`, `canceled` or `to_check`, the confirmed ones to be checked
    #[param(example = "waiting")]
    status: Option<String>,
    broker_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/broker-debits",
    operation_id = "finance_broker_debit_list",
    tag = "finance",
    security(("session" = [])),
    params(BrokerDebitListQuery),
    responses(
        (status = 200, description = "What brokers have to give back of commissions already paid of loads undone, newest first; empty while the feature is off", body = BrokerDebitListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `commission:read` or `title:read`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 422, description = "An unknown `status` or a page out of range (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<BrokerDebitListQuery>,
) -> Result<Json<BrokerDebitListBody>, UseCaseError> {
    let response =
        ListBrokerDebitsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListBrokerDebitsRequest {
                    page: query.page,
                    per_page: query.per_page,
                    status: query.status,
                    broker_id: query.broker_id,
                },
            )
            .await?;
    Ok(Json(BrokerDebitListBody {
        data: response
            .data
            .iter()
            .map(|debit| BrokerDebitData::new(debit, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/broker-debits/{id}",
    operation_id = "finance_broker_debit_get",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The proposal's id")),
    responses(
        (status = 200, description = "The proposal, with everything that happened to it", body = BrokerDebitBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `commission:read` or `title:read`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such proposal in the company, or the feature is off (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<BrokerDebitBody>, UseCaseError> {
    let response = GetBrokerDebitUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetBrokerDebitRequest { id })
        .await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/broker-debits/{id}/confirm",
    operation_id = "finance_broker_debit_confirm",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The proposal's id")),
    request_body = ConfirmBrokerDebitBody,
    responses(
        (status = 200, description = "The proposal, confirmed, with its receivable", body = BrokerDebitBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `commission:read`, `title:read` or `title:create`, or not a person on the screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such proposal in the company, its broker was removed, or the feature is off (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another `version`, already decided, left by itself, or worth another amount now, which is saved (`broker_debit_changed`); expense categories have both names of its category (`category_name_in_use`); two people at the same instant (`conflict`)", body = ErrorBody),
        (status = 422, description = "A due date missing or before today (`invalid` on `due_on`), or a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn confirm(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ConfirmBrokerDebitBody>,
) -> Result<Json<BrokerDebitBody>, UseCaseError> {
    let response =
        ConfirmBrokerDebitUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ConfirmBrokerDebitRequest {
                    id,
                    version: body.version,
                    due_on: body.due_on,
                },
            )
            .await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/broker-debits/{id}/decline",
    operation_id = "finance_broker_debit_decline",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The proposal's id")),
    request_body = DeclineBrokerDebitBody,
    responses(
        (status = 200, description = "The proposal, declined: nothing is charged", body = BrokerDebitBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner, or not a person on the screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such proposal in the company, or the feature is off (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another `version`, already decided, or left by itself (`broker_debit_changed`); two people at the same instant (`conflict`)", body = ErrorBody),
        (status = 422, description = "A reason too short, too long or with a control character (`invalid` on `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn decline(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<DeclineBrokerDebitBody>,
) -> Result<Json<BrokerDebitBody>, UseCaseError> {
    let response =
        DeclineBrokerDebitUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                DeclineBrokerDebitRequest {
                    id,
                    version: body.version,
                    reason: body.reason,
                },
            )
            .await?;
    Ok(Json(response.into()))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::application::usecases::fixtures::{date, moment};
    use crate::enterprise::value_objects::broker_debit::{BrokerDebitCause, BrokerDebitStatus};
    use crate::enterprise::value_objects::reversal_reason::ReversalReason;

    const DAYS: [&str; 4] = [
        "2026-03-20T14:10:00Z",
        "2026-03-22T13:00:00Z",
        "2026-03-23T13:00:00Z",
        "2026-03-24T13:00:00Z",
    ];

    /// R$ 40,00 proposed, and then each change in its day.
    fn debit(
        status: BrokerDebitStatus,
        changes: &[(BrokerDebitEventKind, Option<BrokerDebitCause>, i64)],
    ) -> BrokerDebitLine {
        let proposal_id = Uuid::now_v7();
        BrokerDebitLine {
            proposal_id,
            status,
            broker_id: Uuid::now_v7(),
            contract_id: Uuid::now_v7(),
            sale_id: Uuid::now_v7(),
            sold_on: date("2026-03-12"),
            quantity: 30_000_000,
            undone_on: date("2026-03-20"),
            undone_reason: ReversalReason::SaleCanceled,
            commission_amount: 5_000,
            proposed_amount: 4_000,
            created_at: moment(DAYS[0]),
            events: (1..)
                .zip(changes)
                .zip(&DAYS[1..])
                .map(|((seq, (kind, cause, amount)), at)| BrokerDebitEvent {
                    id: Uuid::now_v7(),
                    company_id: Uuid::now_v7(),
                    proposal_id,
                    seq,
                    kind: *kind,
                    cause: *cause,
                    amount: *amount,
                    title_id: None,
                    reason: (*kind == BrokerDebitEventKind::Declined)
                        .then(|| "Acertado por fora".to_string()),
                    created_by: None,
                    created_at: moment(at),
                })
                .collect(),
        }
    }

    fn shown(debit: &BrokerDebitLine) -> Value {
        serde_json::to_value(BrokerDebitDetailData::new(debit, &Labels::default())).unwrap()
    }

    #[test]
    fn a_debit_just_proposed_is_worth_all_of_it_at_its_first_version() {
        let shown = shown(&debit(BrokerDebitStatus::Waiting, &[]));

        assert_eq!(shown["version"], 1);
        assert_eq!(shown["amount"], 4_000);
        assert_eq!(shown["last_change"], Value::Null);
        assert_eq!(shown["decided_at"], Value::Null);
        assert_eq!(
            shown["events"],
            json!([{
                "kind": "proposed", "cause": null, "amount_before": 0, "amount_after": 4_000,
                "by_name": null, "at": DAYS[0],
            }])
        );
    }

    #[test]
    fn a_declined_debit_keeps_what_the_system_changed_before() {
        let shown = shown(&debit(
            BrokerDebitStatus::Declined,
            &[
                (
                    BrokerDebitEventKind::Reduced,
                    Some(BrokerDebitCause::PaymentUndone),
                    3_000,
                ),
                (BrokerDebitEventKind::Declined, None, 3_000),
            ],
        ));

        assert_eq!(shown["version"], 3);
        assert_eq!(
            (&shown["amount"], &shown["status"]),
            (&json!(3_000), &json!("declined"))
        );
        assert_eq!(
            shown["last_change"],
            json!({
                "kind": "reduced", "cause": "payment_undone", "amount_before": 4_000,
                "amount_after": 3_000, "at": DAYS[1],
            })
        );
        assert_eq!(shown["decided_at"], DAYS[2]);
        assert_eq!(shown["decline_reason"], "Acertado por fora");
        assert_eq!(shown["events"].as_array().unwrap().len(), 3);
        assert_eq!(shown["events"][2]["amount_before"], 3_000);
    }

    #[test]
    fn a_refusal_taken_back_is_no_decision() {
        let shown = shown(&debit(
            BrokerDebitStatus::Waiting,
            &[
                (BrokerDebitEventKind::Declined, None, 4_000),
                (BrokerDebitEventKind::Reopened, None, 4_000),
            ],
        ));

        assert_eq!(shown["decided_at"], Value::Null);
        assert_eq!(shown["decline_reason"], Value::Null);
    }
}
