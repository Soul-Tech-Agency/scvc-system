//! A balance between two companies of the same owner paid on both sides at once (SOC-22), and the
//! balances that can't be because the companies already differ.
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::intercompany_not_charged::PairState;
use crate::application::repositories::traits::sharing_repository::DifferingBalance;
use crate::application::usecases::intercompany::both_sides::{
    BOTH_SIDES_PAYMENT_ACTIVE, BothSidesTerms, GetBothSidesTermsUseCase,
    ListDifferingBalancesUseCase, ONE_SIDE_REFUSED_ACTIVE, SettleBothSidesRequest,
    SettleBothSidesUseCase, both_sides_payment_off,
};
use crate::application::usecases::intercompany::reverse_both_sides::{
    ReverseBothSidesRequest, ReverseBothSidesUseCase,
};
use crate::enterprise::entities::intercompany_settlement::IntercompanySettlement;

/// Lets the tests turn the payment on while a release has it off.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct BothSidesSwitch(pub bool);

pub(super) type Switch = Option<Extension<BothSidesSwitch>>;

pub(super) fn payment_on(switch: Switch) -> bool {
    switch.map_or(
        BOTH_SIDES_PAYMENT_ACTIVE,
        |Extension(BothSidesSwitch(on))| on,
    )
}

/// Lets the tests refuse the payment of one side alone while a release lets it through.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct OneSideSwitch(pub bool);

pub(super) type OneSide = Option<Extension<OneSideSwitch>>;

pub(super) fn one_side_refused(switch: OneSide) -> bool {
    switch.map_or(
        ONE_SIDE_REFUSED_ACTIVE && BOTH_SIDES_PAYMENT_ACTIVE,
        |Extension(OneSideSwitch(on))| on,
    )
}

/// One title of the active company; the other company's is found by the server
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SettleBothSidesBody {
    /// The receivable or the payable of a payment between the two companies
    title_id: Uuid,
    /// The version of `title_id` the screen read
    #[schema(example = 3)]
    version: i64,
    /// An account of the active company, not a credit card's
    account_id: Uuid,
    /// An account of the other company, not a credit card's
    other_account_id: Uuid,
    /// Cents, above 0 and at most what is open in the oldest open installment
    #[schema(example = 100_000, minimum = 1)]
    amount: i64,
    /// Today (Brasília) or earlier, not before the opening of either account
    #[schema(example = "2026-12-14")]
    settled_on: NaiveDate,
}

/// The payment of both sides as the active company sees it
#[derive(Debug, Serialize, ToSchema)]
pub struct SettledBothSidesData {
    id: Uuid,
    /// The settlement of the active company
    #[schema(required = true)]
    settlement_id: Option<Uuid>,
    #[schema(example = "Fazenda Exemplo")]
    other_company_name: String,
    amount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
}

impl SettledBothSidesData {
    fn new(pair: &IntercompanySettlement, company_id: Uuid) -> Self {
        Self {
            id: pair.id,
            settlement_id: pair.record_of(company_id),
            other_company_name: pair.other_company_name(company_id).to_string(),
            amount: pair.amount,
            settled_on: pair.settled_on,
            created_at: pair.created_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettledBothSidesBody {
    data: SettledBothSidesData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReverseBothSidesBody {
    /// The reason of the reversal
    #[schema(example = "Lançado na conta errada.")]
    reason: String,
    /// The version of the active company's title
    #[schema(example = 4)]
    version: i64,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BothSidesTermsQuery {
    /// The receivable or the payable of a payment between the two companies
    title_id: Uuid,
}

/// An account of the other company, without its balance
#[derive(Debug, Serialize, ToSchema)]
pub struct OtherCompanyAccountData {
    id: Uuid,
    #[schema(example = "Banco Exemplo")]
    name: String,
}

/// What the screen needs to pay a balance in both companies
#[derive(Debug, Serialize, ToSchema)]
pub struct BothSidesTermsData {
    #[schema(example = "Fazenda Exemplo")]
    other_company_name: String,
    /// The current version of the title
    version: i64,
    /// Open in the oldest open installment: the most one payment takes
    open_amount: i64,
    /// What is open differs between the companies: the payment of both sides is refused
    differs: bool,
    /// The other company's accounts by name, without credit cards
    other_accounts: Vec<OtherCompanyAccountData>,
}

impl From<BothSidesTerms> for BothSidesTermsData {
    fn from(terms: BothSidesTerms) -> Self {
        Self {
            other_company_name: terms.other_company_name,
            version: terms.version,
            open_amount: terms.open_amount,
            differs: terms.differs,
            other_accounts: terms
                .other_accounts
                .into_iter()
                .map(|(id, name)| OtherCompanyAccountData { id, name })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BothSidesTermsBody {
    data: BothSidesTermsData,
}

/// A balance with a different open amount in each company
#[derive(Debug, Serialize, ToSchema)]
pub struct DifferingBalanceData {
    /// The title of the active company
    title_id: Uuid,
    open_amount: i64,
    #[schema(example = "Fazenda Exemplo")]
    other_company_name: String,
    other_open_amount: i64,
}

impl From<DifferingBalance> for DifferingBalanceData {
    fn from(balance: DifferingBalance) -> Self {
        Self {
            title_id: balance.title_id,
            open_amount: balance.open_amount,
            other_company_name: balance.other_company_name,
            other_open_amount: balance.other_open_amount,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DifferingBalanceListBody {
    data: Vec<DifferingBalanceData>,
}

#[utoipa::path(
    post,
    path = "/intercompany-settlements/both-sides",
    operation_id = "finance_intercompany_both_sides_register",
    tag = "finance",
    security(("session" = [])),
    params(
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per payment, sent again with every retry of the same request. For 7 days, the same key and body answer what the first request saved, and save nothing"),
    ),
    request_body = SettleBothSidesBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: what the first request saved; nothing is saved", body = SettledBothSidesBody),
        (status = 201, description = "Both companies in one commit: the money leaves an account of who owes and enters an account of who receives, and each title is settled by the same amount", body = SettledBothSidesBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create` and `account:read` in both companies, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title in the company, its payment was reversed, or no such account in its company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Either title changed since `version` or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `amount`, `settled_on`, `account_id` or `other_account_id` (a credit card); `intercompany_settlement_titles` (not a balance between two companies); `intercompany_payment_side_purged` (the other company's data was erased); `intercompany_sides_differ` (what is open differs between the companies: nothing is adjusted); `settlement_exceeds_installment`; `period_closed` (closed in either company, named); `idempotency_key_reused` or `idempotency_record_removed`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(state): PairState,
    switch: Switch,
    actor: Actor,
    request: Result<IdempotentJson<SettleBothSidesBody>, Response>,
) -> Response {
    if let Err(error) = actor.require("settlement:create") {
        return error.into_response();
    }
    if !payment_on(switch) {
        return both_sides_payment_off().into_response();
    }
    let (request, retry) = match request {
        Ok(IdempotentJson(request, retry)) => (request, retry),
        Err(rejection) => return rejection,
    };
    match SettleBothSidesUseCase::new(state.repositories.clone(), state.owners.clone())
        .handle(
            &actor,
            SettleBothSidesRequest {
                title_id: request.title_id,
                version: request.version,
                account_id: request.account_id,
                other_account_id: request.other_account_id,
                amount: request.amount,
                settled_on: request.settled_on,
                retry,
            },
        )
        .await
    {
        Ok(response) => (
            if response.replayed {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            },
            Json(SettledBothSidesBody {
                data: SettledBothSidesData::new(&response.data, actor.company_id()),
            }),
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    get,
    path = "/intercompany-settlements/both-sides",
    operation_id = "finance_intercompany_both_sides_terms",
    tag = "finance",
    security(("session" = [])),
    params(BothSidesTermsQuery),
    responses(
        (status = 200, description = "What is open, the title's version and the accounts of the other company the payment may use. Changes nothing", body = BothSidesTermsBody),
        (status = 400, description = "Malformed request (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create` and `account:read` in both companies, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title in the company, or its payment was reversed (`not_found`)", body = ErrorBody),
        (status = 422, description = "`intercompany_settlement_titles` (not a balance between two companies); `intercompany_payment_side_purged` (the other company's data was erased)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn terms(
    State(state): PairState,
    switch: Switch,
    actor: Actor,
    ApiQuery(query): ApiQuery<BothSidesTermsQuery>,
) -> Result<Json<BothSidesTermsBody>, UseCaseError> {
    if !payment_on(switch) {
        return Err(both_sides_payment_off());
    }
    let terms = GetBothSidesTermsUseCase::new(state.repositories.clone(), state.owners.clone())
        .handle(&actor, query.title_id)
        .await?;
    Ok(Json(BothSidesTermsBody { data: terms.into() }))
}

#[utoipa::path(
    post,
    path = "/intercompany-settlements/both-sides/{id}/reverse",
    operation_id = "finance_intercompany_both_sides_reverse",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The `both_sides.id` of either company's settlement")),
    request_body = ReverseBothSidesBody,
    responses(
        (status = 200, description = "Undone in both companies in one commit, from either: both settlements and both transactions leave, and both titles open again. Everything is kept in the history, with who and why, and the attached proofs stay", body = SettledBothSidesBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:delete` in either company, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such payment in the company, or it was already undone (`not_found`)", body = ErrorBody),
        (status = 409, description = "The active company's title changed since `version`, or either title at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`; `intercompany_settlement_side_purged` (the other company's data was erased: undo this side alone); `installment_marked_for_reimbursement`; an account removed since; `period_closed` (closed in either company, named)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reverse(
    State(state): PairState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    request: Result<ApiJson<ReverseBothSidesBody>, Response>,
) -> Response {
    if let Err(error) = actor.require("settlement:delete") {
        return error.into_response();
    }
    let request = match request {
        Ok(ApiJson(request)) => request,
        Err(rejection) => return rejection,
    };
    match ReverseBothSidesUseCase::new(state.repositories.clone(), state.owners.clone())
        .handle(
            &actor,
            ReverseBothSidesRequest {
                id,
                reason: request.reason,
                version: request.version,
            },
        )
        .await
    {
        Ok(pair) => Json(SettledBothSidesBody {
            data: SettledBothSidesData::new(&pair, actor.company_id()),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    get,
    path = "/intercompany-settlements/differing",
    operation_id = "finance_intercompany_differing_list",
    tag = "finance",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every balance of a live payment between the active company and another whose open amount differs between the two, the latest payment first; only with companies where the user may read titles too. Changes nothing", body = DifferingBalanceListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn differing(State(state): PairState, actor: Actor) -> Response {
    match ListDifferingBalancesUseCase::new(state.repositories.clone(), state.owners.clone())
        .handle(&actor)
        .await
    {
        Ok(balances) => Json(DifferingBalanceListBody {
            data: balances.into_iter().map(Into::into).collect(),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}
