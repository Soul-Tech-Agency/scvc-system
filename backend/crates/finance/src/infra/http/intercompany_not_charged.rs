//! "Não cobrar" on a balance between two companies of the same owner (#140 N2, ADR 0042 amendment
//! A3). Every route answers in the active company's view; of the other company, only its name, its
//! title's kind and whether the amount fits.
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::Actor;
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody, IdempotentJson};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use super::intercompany_both_sides;
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::usecases::Repositories;
use crate::application::usecases::intercompany::not_charged::KIND;
use crate::application::usecases::intercompany::not_charged::preview::{
    IntercompanyNotChargedPreview, PreviewIntercompanyNotChargedUseCase,
};
use crate::application::usecases::intercompany::not_charged::register::{
    RegisterIntercompanyNotChargedRequest, RegisterIntercompanyNotChargedUseCase,
};
use crate::application::usecases::intercompany::not_charged::reverse::{
    ReverseIntercompanyNotChargedRequest, ReverseIntercompanyNotChargedUseCase,
};
use crate::application::usecases::not_charged::token::PreviewKey;
use crate::application::usecases::not_charged::{NotChargedInput, require_owner_on_screen};
use crate::enterprise::entities::intercompany_settlement::IntercompanySettlement;
use crate::infra::database::repositories;

#[derive(Clone)]
pub struct OwnerDirectoryHandle(pub(super) Arc<dyn OwnerDirectory>);

/// `None` until `app` calls `with_owner_directory`: `can_not_charge_pair` and
/// `can_settle_both_sides` are then `false`.
pub(super) type Owners = Option<Extension<OwnerDirectoryHandle>>;

/// Lets the title read of a finance router say whether the caller may "Não cobrar" it, or pay it,
/// in both companies.
pub fn with_owner_directory(router: Router, owners: Arc<dyn OwnerDirectory>) -> Router {
    router.layer(Extension(OwnerDirectoryHandle(owners)))
}

pub struct IntercompanyNotChargedHttp {
    pub(super) repositories: Repositories,
    pub(super) owners: Arc<dyn OwnerDirectory>,
    key: PreviewKey,
}

pub(super) type PairState = State<Arc<IntercompanyNotChargedHttp>>;

/// `app` merges this router beside `sharing_router`, with the party ownership port and the same
/// preview key as `not_charged_router`.
pub fn intercompany_not_charged_router(
    pool: PgPool,
    owners: Arc<dyn OwnerDirectory>,
    key: PreviewKey,
) -> Router {
    Router::new()
        .route("/intercompany-settlements/preview", post(preview))
        .route("/intercompany-settlements", post(register))
        .route("/intercompany-settlements/{id}/reverse", post(reverse))
        .route(
            "/intercompany-settlements/both-sides",
            get(intercompany_both_sides::terms).post(intercompany_both_sides::register),
        )
        .route(
            "/intercompany-settlements/both-sides/{id}/reverse",
            post(intercompany_both_sides::reverse),
        )
        .route(
            "/intercompany-settlements/differing",
            get(intercompany_both_sides::differing),
        )
        .with_state(Arc::new(IntercompanyNotChargedHttp {
            repositories: repositories(&pool),
            owners,
            key,
        }))
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IntercompanySettlementKind {
    NotCharged,
}

/// One title of the active company; the other company's is found by the server
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct IntercompanySettlementPreviewBody {
    kind: IntercompanySettlementKind,
    /// An inter-company title of the active company, receivable or payable
    title_id: Uuid,
    /// Cents, above 0 and at most what is open in both companies
    #[schema(example = 800_000, minimum = 1)]
    amount: i64,
    /// Today (Brasília) or earlier, not before the issue date of either title
    #[schema(example = "2026-12-14")]
    settled_on: NaiveDate,
    /// Trimmed (Unicode spaces too); 10 to 200 characters; no control character
    #[schema(
        example = "Despesa da outra companhia que não será cobrada.",
        min_length = 10,
        max_length = 200
    )]
    reason: String,
    /// The version of `title_id` the screen read
    #[schema(example = 3)]
    version: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterIntercompanySettlementBody {
    kind: IntercompanySettlementKind,
    title_id: Uuid,
    #[schema(example = 800_000, minimum = 1)]
    amount: i64,
    #[schema(example = "2026-12-14")]
    settled_on: NaiveDate,
    #[schema(
        example = "Despesa da outra companhia que não será cobrada.",
        min_length = 10,
        max_length = 200
    )]
    reason: String,
    #[schema(example = 3)]
    version: i64,
    /// The token of the preview just shown
    preview_token: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReverseIntercompanySettlementBody {
    /// The reason of the reversal, 10 to 200 characters
    #[schema(
        example = "Lançado na conta errada.",
        min_length = 10,
        max_length = 200
    )]
    reason: String,
    /// The version of the active company's title
    #[schema(example = 4)]
    version: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanySettlementThisCompanyData {
    #[schema(example = "Cerealista Exemplo")]
    company_name: String,
    #[schema(example = "receivable")]
    title_kind: String,
    description: String,
    amount: i64,
    open_amount: i64,
    open_after: i64,
}

/// No figure, no description and no id of the other company
#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanySettlementOtherCompanyData {
    #[schema(example = "Fazenda Exemplo")]
    company_name: String,
    #[schema(example = "payable")]
    title_kind: String,
    /// The amount fits what is open there: always `true`, a preview that doesn't fit is refused
    fits: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanySettlementPreviewData {
    this_company: IntercompanySettlementThisCompanyData,
    other_company: IntercompanySettlementOtherCompanyData,
    amount: i64,
    settled_on: NaiveDate,
    reason: String,
    /// 15 minutes
    preview_token: String,
}

impl From<IntercompanyNotChargedPreview> for IntercompanySettlementPreviewData {
    fn from(preview: IntercompanyNotChargedPreview) -> Self {
        Self {
            this_company: IntercompanySettlementThisCompanyData {
                company_name: preview.company_name,
                title_kind: preview.title.kind().as_str().to_string(),
                description: preview.title.description().to_string(),
                amount: preview.title.amount(),
                open_amount: preview.title.open_amount(),
                open_after: preview.open_after,
            },
            other_company: IntercompanySettlementOtherCompanyData {
                company_name: preview.other_company_name,
                title_kind: preview.other_title_kind.as_str().to_string(),
                fits: true,
            },
            amount: preview.amount,
            settled_on: preview.settled_on,
            reason: preview.reason,
            preview_token: preview.preview_token,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanySettlementPreviewResponseBody {
    data: IntercompanySettlementPreviewData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanySettlementReversalData {
    at: DateTime<Utc>,
    reason: String,
}

/// The pair as the active company sees it: its own offset and the other company's name
#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanySettlementData {
    id: Uuid,
    #[schema(example = "not_charged")]
    kind: String,
    #[schema(required = true)]
    offset_id: Option<Uuid>,
    #[schema(example = "Fazenda Exemplo")]
    other_company_name: String,
    amount: i64,
    settled_on: NaiveDate,
    reason: String,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    reversed: Option<IntercompanySettlementReversalData>,
}

impl IntercompanySettlementData {
    fn new(pair: &IntercompanySettlement, company_id: Uuid) -> Self {
        Self {
            id: pair.id,
            kind: KIND.to_string(),
            offset_id: pair.record_of(company_id),
            other_company_name: pair.other_company_name(company_id).to_string(),
            amount: pair.amount,
            settled_on: pair.settled_on,
            reason: pair.reason.clone(),
            created_at: pair.created_at,
            reversed: pair
                .reversal
                .as_ref()
                .map(|reversal| IntercompanySettlementReversalData {
                    at: reversal.reversed_at,
                    reason: reversal.reason.clone(),
                }),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanySettlementBody {
    data: IntercompanySettlementData,
}

#[utoipa::path(
    post,
    path = "/intercompany-settlements/preview",
    operation_id = "finance_intercompany_settlement_preview",
    tag = "finance",
    security(("session" = [])),
    request_body = IntercompanySettlementPreviewBody,
    responses(
        (status = 200, description = "Writes nothing. The active company's side (its title's description, amount, open amount and what stays open), the other company's name and its title's kind, the reason as it will be stored, and the `preview_token` to send on the register", body = IntercompanySettlementPreviewResponseBody),
        (status = 400, description = "Malformed request, another `kind` or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner of the active company, an integration key, or an assistant connection (`forbidden`), checked before the body is validated; not an owner of the other company, or that company was deleted (`forbidden`, the same answer)", body = ErrorBody),
        (status = 404, description = "No such title in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed since `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`, `settled_on` (after today, or before either title's issue date) or `amount`; `intercompany_settlement_titles` (not a balance between two companies); `intercompany_payment_side_purged` (the other company's data was erased); `settlement_exceeds_installment` (above what is open in this company, or in the other, never saying how much); `period_closed` (the month of its date is closed in either company, named)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview(
    State(state): PairState,
    actor: Actor,
    request: Result<ApiJson<IntercompanySettlementPreviewBody>, Response>,
) -> Response {
    if let Err(error) = require_owner_on_screen(&actor) {
        return error.into_response();
    }
    let request = match request {
        Ok(ApiJson(request)) => request,
        Err(rejection) => return rejection,
    };
    let IntercompanySettlementPreviewBody {
        kind: IntercompanySettlementKind::NotCharged,
        title_id,
        amount,
        settled_on,
        reason,
        version,
    } = request;
    match PreviewIntercompanyNotChargedUseCase::new(
        state.repositories.clone(),
        state.owners.clone(),
        state.key.clone(),
    )
    .handle(
        &actor,
        NotChargedInput {
            title_id,
            amount,
            settled_on,
            reason,
            version,
            reverse_commission: false,
        },
    )
    .await
    {
        Ok(response) => Json(IntercompanySettlementPreviewResponseBody {
            data: response.data.into(),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    post,
    path = "/intercompany-settlements",
    operation_id = "finance_intercompany_settlement_register",
    tag = "finance",
    security(("session" = [])),
    params(
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per register, sent again with every retry of the same request. For 7 days, the same key and body answer what the first request saved, and save nothing"),
    ),
    request_body = RegisterIntercompanySettlementBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the pair the first request saved; nothing is saved", body = IntercompanySettlementBody),
        (status = 201, description = "Both companies in one commit: the pair, one `intercompany_not_charged` offset in each and its settlements over the open installments, oldest due date first; no account and no transaction", body = IntercompanySettlementBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, another `kind` or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "As the preview (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title in the company, it was removed, or its payment was reversed meanwhile (`not_found`)", body = ErrorBody),
        (status = 409, description = "Either title changed since `version` or at the same time (`conflict`), or since the preview, or the body differs from it, or the token expired (`preview_stale`)", body = ErrorBody),
        (status = 422, description = "As the preview; the `Idempotency-Key` already saved a register with another body (`idempotency_key_reused`), or that one was reversed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(state): PairState,
    actor: Actor,
    request: Result<IdempotentJson<RegisterIntercompanySettlementBody>, Response>,
) -> Response {
    if let Err(error) = require_owner_on_screen(&actor) {
        return error.into_response();
    }
    let (request, retry) = match request {
        Ok(IdempotentJson(request, retry)) => (request, retry),
        Err(rejection) => return rejection,
    };
    let RegisterIntercompanySettlementBody {
        kind: IntercompanySettlementKind::NotCharged,
        title_id,
        amount,
        settled_on,
        reason,
        version,
        preview_token,
    } = request;
    match RegisterIntercompanyNotChargedUseCase::new(
        state.repositories.clone(),
        state.owners.clone(),
        state.key.clone(),
    )
    .handle(
        &actor,
        RegisterIntercompanyNotChargedRequest {
            input: NotChargedInput {
                title_id,
                amount,
                settled_on,
                reason,
                version,
                reverse_commission: false,
            },
            preview_token,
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
            Json(IntercompanySettlementBody {
                data: IntercompanySettlementData::new(&response.data, actor.company_id()),
            }),
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    post,
    path = "/intercompany-settlements/{id}/reverse",
    operation_id = "finance_intercompany_settlement_reverse",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The pair's id")),
    request_body = ReverseIntercompanySettlementBody,
    responses(
        (status = 200, description = "Reversed whole, from either company: both companies' rows are kept, marked reversed with who and why, and both titles open again", body = IntercompanySettlementBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "As the preview (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such pair in the company, or it was already reversed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The active company's title changed since `version`, or either title at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason` (10 to 200 characters, no control or invisible character); `intercompany_settlement_side_purged` (the other company's data was erased); `period_closed` (the month of its date is closed in either company, named)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reverse(
    State(state): PairState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    request: Result<ApiJson<ReverseIntercompanySettlementBody>, Response>,
) -> Response {
    if let Err(error) = require_owner_on_screen(&actor) {
        return error.into_response();
    }
    let request = match request {
        Ok(ApiJson(request)) => request,
        Err(rejection) => return rejection,
    };
    match ReverseIntercompanyNotChargedUseCase::new(
        state.repositories.clone(),
        state.owners.clone(),
    )
    .handle(
        &actor,
        ReverseIntercompanyNotChargedRequest {
            id,
            reason: request.reason,
            version: request.version,
        },
    )
    .await
    {
        Ok(response) => Json(IntercompanySettlementBody {
            data: IntercompanySettlementData::new(&response.data, actor.company_id()),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}
