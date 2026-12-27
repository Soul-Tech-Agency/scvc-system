mod chart_data;
mod data;
#[cfg(test)]
mod pinned_catalog;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::Deserialize;
use shared_kernel::http::{ApiJson, ErrorBody, error_response};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::evaluation::timings::EvaluationTimings;
use crate::application::ports::catalog_options::CatalogOptions;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::usecases::dashboard::catalog::{
    GetDashboardCatalogRequest, GetDashboardCatalogUseCase,
};
use crate::application::usecases::dashboard::get::GetDashboardUseCase;
use crate::application::usecases::dashboard::preview::{
    PreviewCardRequest, PreviewCardUseCase, PreviewedCard,
};
use crate::application::usecases::dashboard::preview_chart::{
    PreviewChartRequest, PreviewChartUseCase, PreviewedChart,
};
use crate::application::usecases::dashboard::reset::{
    ResetDashboardRequest, ResetDashboardUseCase,
};
use crate::application::usecases::dashboard::suggest::{
    SuggestDashboardRequest, SuggestDashboardUseCase,
};
use crate::application::usecases::dashboard::update::{
    UpdateDashboardError, UpdateDashboardRequest, UpdateDashboardUseCase,
};
use crate::application::usecases::dashboard::values::{
    GetDashboardValuesRequest, GetDashboardValuesUseCase,
};
use crate::application::usecases::dashboard::wrong_kind;
use crate::enterprise::entities::card::Card;
use crate::enterprise::value_objects::card_field::{MAX_CARDS, PREVIEW, PREVIEW_USES, USES};
use crate::enterprise::value_objects::formula::invalid;
use crate::infra::database::dashboard_repository::PgDashboardRepository;
use crate::infra::layout_json::{self, AnyCardJson, CardJson, LayoutError, SentCardJson};
use chart_data::{DashboardChartPreviewCardInput, DashboardChartValueBody};
use data::{
    DashboardBody, DashboardCardInput, DashboardCardValueBody, DashboardCatalogBody,
    DashboardLayoutCardInput, DashboardSuggestionsBody, DashboardSuggestionsInput,
    DashboardValuesBody, DashboardVersionInput,
};

const LAYOUT_BODY_LIMIT: usize = 36 * 1024;

struct UseCases {
    get: GetDashboardUseCase,
    update: UpdateDashboardUseCase,
    reset: ResetDashboardUseCase,
    suggest: SuggestDashboardUseCase,
    catalog: GetDashboardCatalogUseCase,
    values: GetDashboardValuesUseCase,
    preview: PreviewCardUseCase,
    preview_chart: PreviewChartUseCase,
}

type DashboardState = State<Arc<UseCases>>;
type ActiveKind = Option<Extension<CompanyKind>>;

pub fn router(
    pool: PgPool,
    sources: Arc<dyn EvaluationSources>,
    options: Arc<dyn CatalogOptions>,
) -> Router {
    let dashboards = Arc::new(PgDashboardRepository::new(pool));
    let timings = Arc::new(EvaluationTimings::default());
    let usecases = UseCases {
        get: GetDashboardUseCase::new(dashboards.clone()),
        update: UpdateDashboardUseCase::new(dashboards.clone(), sources.clone()),
        reset: ResetDashboardUseCase::new(dashboards.clone()),
        suggest: SuggestDashboardUseCase::new(dashboards.clone(), sources.clone()),
        catalog: GetDashboardCatalogUseCase::new(options),
        values: GetDashboardValuesUseCase::new(
            dashboards.clone(),
            sources.clone(),
            timings.clone(),
        ),
        preview: PreviewCardUseCase::new(dashboards.clone(), sources.clone(), timings.clone()),
        preview_chart: PreviewChartUseCase::new(dashboards, sources, timings),
    };
    Router::new()
        .route("/dashboard", get(read).put(update).delete(reset))
        .route("/dashboard/suggestions", post(suggest))
        .route("/dashboard/catalog", get(catalog))
        .route("/dashboard/values", get(values))
        .route("/dashboard/preview", post(preview))
        .route("/dashboard/charts/preview", post(preview_chart))
        .layer(DefaultBodyLimit::max(LAYOUT_BODY_LIMIT))
        .with_state(Arc::new(usecases))
}

fn active_company_kind(kind: ActiveKind) -> Result<CompanyKind, UseCaseError> {
    kind.map(|Extension(kind)| kind)
        .ok_or_else(|| RepositoryError::Unexpected("the active company kind is missing".into()))
        .map_err(UseCaseError::from)
}

enum Refusal {
    Malformed,
    UseCase(UseCaseError),
}

impl From<LayoutError> for Refusal {
    fn from(error: LayoutError) -> Self {
        match error {
            LayoutError::Malformed => Self::Malformed,
            LayoutError::Refused(error) => Self::UseCase(error.into()),
        }
    }
}

impl From<UpdateDashboardError> for Refusal {
    fn from(error: UpdateDashboardError) -> Self {
        match error {
            UpdateDashboardError::Mismatch => Self::Malformed,
            UpdateDashboardError::UseCase(error) => Self::UseCase(error),
        }
    }
}

impl From<UseCaseError> for Refusal {
    fn from(error: UseCaseError) -> Self {
        Self::UseCase(error)
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        match self {
            Self::Malformed => error_response(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "Requisição inválida.",
            ),
            Self::UseCase(error) => error.into_response(),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DashboardInput {
    /// The version read; 0 for the first save.
    #[schema(minimum = 0)]
    version: i32,
    #[schema(value_type = Vec<DashboardLayoutCardInput>, max_items = 24)]
    cards: Vec<SentCardJson>,
    /// The stored `unsupported` cards to remove. One neither here nor in `cards` is kept.
    #[serde(default)]
    remove_unsupported: Vec<Uuid>,
}

/// Exactly one of `card` and `card_id`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DashboardPreviewInput {
    /// An unsaved card.
    #[schema(value_type = DashboardCardInput, required = false)]
    card: Option<AnyCardJson>,
    /// A stored card of the member's layout.
    #[schema(nullable = false)]
    card_id: Option<Uuid>,
    /// The unsaved cards the formula of `card` uses, directly or not. They win over the stored
    /// ones. Only with `card`.
    #[serde(default)]
    #[schema(value_type = Vec<DashboardCardInput>, max_items = 23)]
    uses: Vec<CardJson>,
}

/// Exactly one of the two.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DashboardChartPreviewInput {
    /// An unsaved chart, or a number card for its past months.
    #[schema(value_type = DashboardChartPreviewCardInput, required = false)]
    card: Option<AnyCardJson>,
    /// A stored chart or number card of the member's layout.
    #[schema(nullable = false)]
    card_id: Option<Uuid>,
    /// The unsaved cards a number card uses. A chart uses none: with one, it is refused.
    #[serde(default)]
    #[schema(value_type = Vec<DashboardCardInput>, max_items = 23)]
    uses: Vec<CardJson>,
}

#[utoipa::path(
    get,
    path = "/dashboard",
    operation_id = "dashboard_get",
    tag = "dashboard",
    security(("session" = [])),
    responses(
        (status = 200, description = "The member's own layout and version in the active company; `version` 0 and no cards without a stored one. A stored card this version cannot read is `unsupported`", body = DashboardBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
async fn read(
    State(usecases): DashboardState,
    actor: Actor,
) -> Result<Json<DashboardBody>, UseCaseError> {
    let response = usecases.get.handle(&actor).await?;
    Ok(Json(DashboardBody::new(&response.data)))
}

#[utoipa::path(
    put,
    path = "/dashboard",
    operation_id = "dashboard_put",
    tag = "dashboard",
    security(("session" = [])),
    request_body = DashboardInput,
    responses(
        (status = 200, description = "The layout replaced, with its new version. A metric the member cannot read, and a product or harvest that does not exist in the company, are accepted. An `unsupported` card keeps the stored one unchanged except for the `grid` and `phone` sent, in the position sent; a stored one left out goes back after the card it followed, unless it is in `remove_unsupported`", body = DashboardBody),
        (status = 400, description = "Malformed request, an unknown field, an `unsupported` card or a `remove_unsupported` id that is not stored, a card with the id of an unsupported one, or a body above 36 KB (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 409, description = "A stale `version`, or a card sent or removed as `unsupported` that this version reads (`conflict`)", body = ErrorBody),
        (status = 422, description = "An invalid layout (`invalid`, with `field` as the path, such as `cards/3/formula`), one that needs more than 48 source calls (`field` `cards`), or a `grid` out of the grid, out of the card's sizes or over another one sent (`field` such as `cards/3/grid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Too many evaluations at once (`busy`)", body = ErrorBody),
    )
)]
async fn update(
    State(usecases): DashboardState,
    actor: Actor,
    ApiJson(body): ApiJson<DashboardInput>,
) -> Result<Json<DashboardBody>, Refusal> {
    actor.caller().require_user()?;
    let layout = layout_json::sent_layout(body.cards, body.remove_unsupported)?;
    let response = usecases
        .update
        .handle(
            &actor,
            UpdateDashboardRequest {
                version: body.version,
                layout,
            },
        )
        .await?;
    Ok(Json(DashboardBody::new(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/dashboard",
    operation_id = "dashboard_reset",
    tag = "dashboard",
    security(("session" = [])),
    request_body = DashboardVersionInput,
    responses(
        (status = 200, description = "The layout emptied, with its new version; `version` 0 without a stored one", body = DashboardBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 409, description = "A stale `version` (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
async fn reset(
    State(usecases): DashboardState,
    actor: Actor,
    ApiJson(body): ApiJson<DashboardVersionInput>,
) -> Result<Json<DashboardBody>, UseCaseError> {
    let response = usecases
        .reset
        .handle(
            &actor,
            ResetDashboardRequest {
                version: body.version,
            },
        )
        .await?;
    Ok(Json(DashboardBody::new(&response.data)))
}

#[utoipa::path(
    post,
    path = "/dashboard/suggestions",
    operation_id = "dashboard_suggest",
    tag = "dashboard",
    security(("session" = [])),
    request_body = DashboardSuggestionsInput,
    responses(
        (status = 200, description = "An empty dashboard filled with the suggestions the member can read, the company's kind has and that have a value today, or, with `replace`, every stored card replaced by them in one write; `meta.truncated` says whether some did not fit. When none applies nothing is stored, and the stored layout is answered with the same `version`", body = DashboardSuggestionsBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 409, description = "A stale `version` (`conflict`), or a dashboard with cards without `replace` (`dashboard_not_empty`)", body = ErrorBody),
        (status = 500, description = "Unexpected error, or a source that could not be read (`internal`); nothing is stored", body = ErrorBody),
        (status = 503, description = "Too many evaluations at once (`busy`)", body = ErrorBody),
    )
)]
async fn suggest(
    State(usecases): DashboardState,
    actor: Actor,
    company_kind: ActiveKind,
    ApiJson(body): ApiJson<DashboardSuggestionsInput>,
) -> Result<Json<DashboardSuggestionsBody>, UseCaseError> {
    let response = usecases
        .suggest
        .handle(
            &actor,
            SuggestDashboardRequest {
                version: body.version,
                replace: body.replace,
                company_kind: active_company_kind(company_kind)?,
            },
        )
        .await?;
    Ok(Json(DashboardSuggestionsBody::new(
        &response.data,
        response.truncated,
    )))
}

#[utoipa::path(
    get,
    path = "/dashboard/catalog",
    operation_id = "dashboard_catalog",
    tag = "dashboard",
    security(("session" = [])),
    responses(
        (status = 200, description = "The metrics the member may read and the company's kind has, the ready-made charts the member may read, and the categories (`category:read`; payroll ones only with a payroll permission), accounts (`account:read`), products (`product:read`) and harvests (`harvest:read`) to choose from; a list the member may not read is empty", body = DashboardCatalogBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
async fn catalog(
    State(usecases): DashboardState,
    actor: Actor,
    company_kind: ActiveKind,
) -> Result<Json<DashboardCatalogBody>, UseCaseError> {
    let response = usecases
        .catalog
        .handle(
            &actor,
            GetDashboardCatalogRequest {
                company_kind: active_company_kind(company_kind)?,
            },
        )
        .await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/dashboard/values",
    operation_id = "dashboard_values",
    tag = "dashboard",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every stored number card evaluated live. Charts have their own route, and `unsupported` cards no value. A card with a metric the member cannot read is `no_permission` and carries no value; a source that fails, or is not reached within 20 s, makes only its cards `failed`", body = DashboardValuesBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Too many evaluations at once (`busy`)", body = ErrorBody),
    )
)]
async fn values(
    State(usecases): DashboardState,
    actor: Actor,
    company_kind: ActiveKind,
) -> Result<Json<DashboardValuesBody>, UseCaseError> {
    let response = usecases
        .values
        .handle(
            &actor,
            GetDashboardValuesRequest {
                company_kind: active_company_kind(company_kind)?,
            },
        )
        .await?;
    Ok(Json((&response.data).into()))
}

#[utoipa::path(
    post,
    path = "/dashboard/preview",
    operation_id = "dashboard_preview",
    tag = "dashboard",
    security(("session" = [])),
    request_body = DashboardPreviewInput,
    responses(
        (status = 200, description = "The value of one card, unsaved (`card`) or stored (`card_id`); nothing is stored", body = DashboardCardValueBody),
        (status = 400, description = "Malformed request, an unknown field, or a body above 36 KB (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A `card_id` not in the member's layout, or of an `unsupported` card (`not_found`)", body = ErrorBody),
        (status = 422, description = "Both or neither of `card` and `card_id`, `uses` with a `card_id`, a chart, or an invalid card (`invalid`, with `field`, such as `card/formula`, or `uses` for one of them)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Too many evaluations at once (`busy`)", body = ErrorBody),
    )
)]
async fn preview(
    State(usecases): DashboardState,
    actor: Actor,
    company_kind: ActiveKind,
    ApiJson(body): ApiJson<DashboardPreviewInput>,
) -> Result<Json<DashboardCardValueBody>, Refusal> {
    actor.caller().require_user()?;
    check_uses(&body.uses, body.card_id)?;
    let card = match (body.card, body.card_id) {
        (Some(AnyCardJson::Number(card)), None) => PreviewedCard::Unsaved {
            card: Box::new(layout_json::card(card, PREVIEW)?),
            uses: used_cards(body.uses)?,
        },
        (Some(AnyCardJson::Chart(card)), None) => {
            layout_json::chart_card(card, PREVIEW)?;
            return Err(UseCaseError::from(wrong_kind(PREVIEW.kind)).into());
        }
        (None, Some(id)) => PreviewedCard::Stored(id),
        _ => return Err(one_card().into()),
    };
    let company_kind = active_company_kind(company_kind)?;
    let response = usecases
        .preview
        .handle(&actor, PreviewCardRequest { company_kind, card })
        .await?;
    Ok(Json((&response.data).into()))
}

fn check_uses(uses: &[CardJson], card_id: Option<Uuid>) -> Result<(), UseCaseError> {
    if uses.len() >= MAX_CARDS || (card_id.is_some() && !uses.is_empty()) {
        return Err(invalid(USES, "Esta fórmula usa cards demais. Use no máximo 23.").into());
    }
    Ok(())
}

fn used_cards(uses: Vec<CardJson>) -> Result<Vec<Card>, LayoutError> {
    uses.into_iter()
        .map(|card| layout_json::card(card, PREVIEW_USES))
        .collect()
}

fn one_card() -> UseCaseError {
    invalid(
        "card",
        "Informe um card novo ou o identificador de um card do dashboard.",
    )
    .into()
}

#[utoipa::path(
    post,
    path = "/dashboard/charts/preview",
    operation_id = "dashboard_chart_preview",
    tag = "dashboard",
    security(("session" = [])),
    request_body = DashboardChartPreviewInput,
    responses(
        (status = 200, description = "One chart, or the past months of one number card whose figures are all `finance.account_balance`, `finance.board_price` or the `company`'s `inventory.stock` of one harvest or none, unsaved (`card`) or stored (`card_id`); nothing is stored. Without a permission it needs (`transaction:read` too for the past months of a balance), `no_permission` and no chart", body = DashboardChartValueBody),
        (status = 400, description = "Malformed request, an unknown field or chart id, or a body above 36 KB (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A `card_id` not in the member's layout, or of an `unsupported` card (`not_found`)", body = ErrorBody),
        (status = 422, description = "Both or neither of `card` and `card_id`, a number card with a figure that has no past months, with none or with a value for each harvest (`card/formula` or `card_id`), `uses` with a chart or a `card_id`, or an invalid card (`invalid`, with `field`, such as `card/ready/options/months`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Too many charts at once (`busy`)", body = ErrorBody),
    )
)]
async fn preview_chart(
    State(usecases): DashboardState,
    actor: Actor,
    company_kind: ActiveKind,
    ApiJson(body): ApiJson<DashboardChartPreviewInput>,
) -> Result<Json<DashboardChartValueBody>, Refusal> {
    actor.caller().require_user()?;
    check_uses(&body.uses, body.card_id)?;
    let chart = match (body.card, body.card_id) {
        (Some(AnyCardJson::Chart(card)), None) => {
            let card = layout_json::chart_card(card, PREVIEW)?;
            if !body.uses.is_empty() {
                let refusal = invalid(USES, "Um gráfico não usa outros cards.");
                return Err(UseCaseError::from(refusal).into());
            }
            PreviewedChart::Unsaved(Box::new(card))
        }
        (Some(AnyCardJson::Number(card)), None) => PreviewedChart::UnsavedNumber {
            card: Box::new(layout_json::card(card, PREVIEW)?),
            uses: used_cards(body.uses)?,
        },
        (None, Some(id)) => PreviewedChart::Stored(id),
        _ => return Err(one_card().into()),
    };
    let company_kind = active_company_kind(company_kind)?;
    let response = usecases
        .preview_chart
        .handle(
            &actor,
            PreviewChartRequest {
                company_kind,
                chart,
            },
        )
        .await?;
    Ok(Json((&response).into()))
}

#[derive(OpenApi)]
#[openapi(
    paths(read, update, reset, suggest, catalog, values, preview, preview_chart),
    components(schemas(data::DashboardFunctionArgData)),
    modifiers(&ActiveCompanyHeader)
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}
