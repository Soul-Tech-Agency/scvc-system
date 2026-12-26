use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::card_label::list::{
    ListCardLabelsRequest, ListCardLabelsUseCase,
};
use crate::application::usecases::card_label::register::{
    RegisterCardLabelRequest, RegisterCardLabelUseCase,
};
use crate::application::usecases::card_label::remove::{
    RemoveCardLabelRequest, RemoveCardLabelUseCase,
};
use crate::application::usecases::card_label::update::{
    UpdateCardLabelRequest, UpdateCardLabelUseCase,
};
use crate::enterprise::entities::person_card_label::PersonCardLabel;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterCardLabelBody {
    /// Never a card number
    #[schema(example = "Cartão da Pessoa Exemplo")]
    name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCardLabelBody {
    /// The label's version as read
    #[schema(example = 0)]
    version: Option<i64>,
    #[schema(example = "Cartão de terceiro")]
    name: String,
}

/// The name of a card that isn't the company's, only for what the company will not pay back
#[derive(Debug, Serialize, ToSchema)]
pub struct CardLabelData {
    id: Uuid,
    #[schema(example = "Cartão da Pessoa Exemplo")]
    name: String,
    version: i64,
    created_at: DateTime<Utc>,
}

impl From<PersonCardLabel> for CardLabelData {
    fn from(label: PersonCardLabel) -> Self {
        Self {
            id: label.id(),
            name: label.name().to_string(),
            version: label.version(),
            created_at: label.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardLabelBody {
    data: CardLabelData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardLabelListBody {
    data: Vec<CardLabelData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CardLabelListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/card-labels",
    operation_id = "finance_card_label_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(CardLabelListQuery),
    responses(
        (status = 200, description = "The company's labels of other people's cards not removed, by name", body = CardLabelListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CardLabelListQuery>,
) -> Result<Json<CardLabelListBody>, UseCaseError> {
    let response = ListCardLabelsUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ListCardLabelsRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(CardLabelListBody {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    post,
    path = "/card-labels",
    operation_id = "finance_card_label_register",
    tag = "finance",
    description = "Names a card that isn't the company's (ADR 0053), only for what the company will not pay back. What it will pay back needs no label: the installment stays open, owed to that person.",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per label, sent again with every retry of the same request. For 7 days, the same key and body answer the label the first request saved, and save nothing")),
    request_body = RegisterCardLabelBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the label the first request saved, as it is now; nothing is saved", body = CardLabelBody),
        (status = 201, description = "The label", body = CardLabelBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another label of the company has this name (`card_label_name_in_use`)", body = ErrorBody),
        (status = 422, description = "Credit cards are not offered yet (`credit_cards_not_offered`); an empty or too long name, or one with a card number (`invalid`, with `field`); the `Idempotency-Key` already saved a record with another body, or the label changed since and the caller lacks `account:read` (`idempotency_key_reused`); the label was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterCardLabelBody>,
) -> Result<(StatusCode, Json<CardLabelBody>), UseCaseError> {
    let response = RegisterCardLabelUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RegisterCardLabelRequest {
                name: body.name,
                retry,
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
        Json(CardLabelBody {
            data: response.data.into(),
        }),
    ))
}

#[utoipa::path(
    patch,
    path = "/card-labels/{id}",
    operation_id = "finance_card_label_update",
    tag = "finance",
    description = "Renames a label, also a removed one: its name still shows in what it paid.",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The label's id")),
    request_body = UpdateCardLabelBody,
    responses(
        (status = 200, description = "The label", body = CardLabelBody),
        (status = 400, description = "Malformed id or body, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such label in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The label changed since `version`, or at the same time (`conflict`); another label of the company has this name (`card_label_name_in_use`)", body = ErrorBody),
        (status = 422, description = "An empty or too long name, or one with a card number (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateCardLabelBody>,
) -> Result<Json<CardLabelBody>, UseCaseError> {
    let response = UpdateCardLabelUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            UpdateCardLabelRequest {
                id,
                version: body.version,
                name: body.name,
            },
        )
        .await?;
    Ok(Json(CardLabelBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    delete,
    path = "/card-labels/{id}",
    operation_id = "finance_card_label_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The label's id")),
    responses(
        (status = 204, description = "Removed (soft); what was paid with it keeps its name"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such label in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The label changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    RemoveCardLabelUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveCardLabelRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
