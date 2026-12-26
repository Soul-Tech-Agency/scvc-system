//! Sharing links and account offers (ADR 0025 S1-A). Every route answers in the active company;
//! no response carries another company's id, only its name.
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::usecases::card::CREDIT_CARDS_OFFERED;
use crate::application::usecases::sharing::list_links::ListSharingLinksUseCase;
use crate::application::usecases::sharing::list_offered::{
    ListOfferedAccountsUseCase, OfferedToCompany,
};
use crate::application::usecases::sharing::register_link::{
    RegisterSharingLinkRequest, RegisterSharingLinkUseCase,
};
use crate::application::usecases::sharing::register_offer::{
    RegisterAccountOfferRequest, RegisterAccountOfferUseCase,
};
use crate::application::usecases::sharing::remove_link::{
    RemoveSharingLinkRequest, RemoveSharingLinkUseCase,
};
use crate::application::usecases::sharing::remove_offer::{
    RemoveAccountOfferRequest, RemoveAccountOfferUseCase,
};
use crate::application::usecases::sharing::{OfferedAccountView, Sharing, SharingLinkView};
use crate::infra::database::repositories;

pub type SharingState = State<Arc<Sharing>>;

/// The sharing routes, the inter-company payments' (ADR 0025 S1-A, S1-B) and the account restore,
/// which withdraws the account's offers. `app` merges this router beside `router`, with the party ownership port.
pub fn sharing_router(pool: PgPool, owners: Arc<dyn OwnerDirectory>) -> Router {
    routes(Sharing {
        repositories: repositories(&pool),
        owners,
        credit_offered: CREDIT_CARDS_OFFERED,
    })
}

/// The same routes as they answer while credit cards are not offered.
#[cfg(test)]
pub fn sharing_router_without_credit(pool: PgPool, owners: Arc<dyn OwnerDirectory>) -> Router {
    routes(Sharing {
        repositories: repositories(&pool),
        owners,
        credit_offered: false,
    })
}

fn routes(state: Sharing) -> Router {
    Router::new()
        .route("/sharing-links", get(list_links).post(register_link))
        .route("/sharing-links/{id}", delete(remove_link))
        .route("/sharing-links/{id}/offers", post(register_offer))
        .route(
            "/sharing-links/{id}/offers/{account_id}",
            delete(remove_offer),
        )
        .route("/offered-accounts", get(list_offered))
        .route("/accounts/{id}/restore", post(super::account::restore))
        .route(
            "/intercompany-payments",
            get(super::intercompany::list).post(super::intercompany::register),
        )
        .route(
            "/intercompany-payments/{id}",
            get(super::intercompany::get).delete(super::intercompany::remove),
        )
        .route(
            "/intercompany-payments/{id}/refunds",
            post(super::intercompany::refund),
        )
        .route(
            "/intercompany-refunds/{id}",
            delete(super::intercompany::remove_refund),
        )
        .with_state(Arc::new(state))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OtherCompanyData {
    #[schema(example = "Fazenda São Carlos")]
    name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkAccountData {
    account_id: Uuid,
    #[schema(example = "Cartão SCVC")]
    account_name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SharingLinkData {
    id: Uuid,
    /// The other company's name only; its id is never answered
    other_company: OtherCompanyData,
    /// `false` when the two companies no longer share an owner: the offers are then unusable
    shared_owner: bool,
    created_at: DateTime<Utc>,
    /// The active company's accounts offered on this link
    offered_by_us: Vec<LinkAccountData>,
    /// The other company's accounts offered to the active company, by name; `[]` while
    /// `shared_owner` is `false`
    offered_to_us: Vec<LinkAccountData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SharingLinkBody {
    data: SharingLinkData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SharingLinkListBody {
    data: Vec<SharingLinkData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OfferedAccountData {
    account_id: Uuid,
    #[schema(example = "Cartão SCVC")]
    account_name: String,
    #[schema(example = "Fazenda São Carlos")]
    company_name: String,
    /// A payment with it may have `installments`; nothing else of the card is shown
    credit_card: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OfferedAccountListBody {
    data: Vec<OfferedAccountData>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterSharingLinkBody {
    /// The other company; the caller must be an owner of it too
    company_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterAccountOfferBody {
    /// An account of the active company, not removed
    account_id: Uuid,
}

fn account_data(view: OfferedAccountView) -> LinkAccountData {
    LinkAccountData {
        account_id: view.account_id,
        account_name: view.account_name,
    }
}

impl From<SharingLinkView> for SharingLinkData {
    fn from(view: SharingLinkView) -> Self {
        Self {
            id: view.id,
            other_company: OtherCompanyData {
                name: view.other_company_name,
            },
            shared_owner: view.shared_owner,
            created_at: view.created_at,
            offered_by_us: view.offered_by_us.into_iter().map(account_data).collect(),
            offered_to_us: view.offered_to_us.into_iter().map(account_data).collect(),
        }
    }
}

impl From<OfferedToCompany> for OfferedAccountData {
    fn from(offer: OfferedToCompany) -> Self {
        Self {
            account_id: offer.account_id,
            account_name: offer.account_name,
            company_name: offer.company_name,
            credit_card: offer.credit_card,
        }
    }
}

#[utoipa::path(
    get,
    path = "/sharing-links",
    operation_id = "finance_sharing_link_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The links where the active company is a side (removed ones left out), `created_at` DESC, `id` DESC, each with the other company's name and the accounts offered either way, by name (ADR 0025)", body = SharingLinkListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner sees the links (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_links(
    State(sharing): SharingState,
    actor: Actor,
) -> Result<Json<SharingLinkListBody>, UseCaseError> {
    let links = ListSharingLinksUseCase::new(Sharing::clone(&sharing))
        .handle(&actor)
        .await?;
    Ok(Json(SharingLinkListBody {
        data: links.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/sharing-links",
    operation_id = "finance_sharing_link_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterSharingLinkBody,
    responses(
        (status = 201, description = "The link, audited in both companies; no account is offered yet", body = SharingLinkBody),
        (status = 400, description = "Malformed body or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner of the active company who is also an owner of `company_id` links them: the same answer for not an owner there, not a member there, or no such company; integration keys too (`forbidden`)", body = ErrorBody),
        (status = 409, description = "The two companies are already linked (`company_link_exists`)", body = ErrorBody),
        (status = 422, description = "`company_id` is the active company (`invalid`, field `company_id`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register_link(
    State(sharing): SharingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterSharingLinkBody>,
) -> Result<(StatusCode, Json<SharingLinkBody>), UseCaseError> {
    let view = RegisterSharingLinkUseCase::new(Sharing::clone(&sharing))
        .handle(
            &actor,
            RegisterSharingLinkRequest {
                company_id: body.company_id,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(SharingLinkBody { data: view.into() }),
    ))
}

#[utoipa::path(
    delete,
    path = "/sharing-links/{id}",
    operation_id = "finance_sharing_link_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The link's id")),
    responses(
        (status = 204, description = "Removed, with its live offers withdrawn in the same commit; past uses stay; audited in both companies"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner of the active company, as a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Not a link of the active company, or already removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_link(
    State(sharing): SharingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    RemoveSharingLinkUseCase::new(Sharing::clone(&sharing))
        .handle(&actor, RemoveSharingLinkRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/sharing-links/{id}/offers",
    operation_id = "finance_account_offer_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The link's id")),
    request_body = RegisterAccountOfferBody,
    responses(
        (status = 201, description = "The link with `offered_by_us` updated; the account is offered to the link's other company (never chosen by the body); audited in both companies", body = SharingLinkBody),
        (status = 400, description = "Malformed body or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner of the active company, as a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Not a link of the active company, or removed; or the account is not the active company's, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The account is already offered on this link (`account_already_offered`), or a change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The two companies no longer share an owner (`link_owner_not_shared`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register_offer(
    State(sharing): SharingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RegisterAccountOfferBody>,
) -> Result<(StatusCode, Json<SharingLinkBody>), UseCaseError> {
    let view = RegisterAccountOfferUseCase::new(Sharing::clone(&sharing))
        .handle(
            &actor,
            RegisterAccountOfferRequest {
                link_id: id,
                account_id: body.account_id,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(SharingLinkBody { data: view.into() }),
    ))
}

#[utoipa::path(
    delete,
    path = "/sharing-links/{id}/offers/{account_id}",
    operation_id = "finance_account_offer_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The link's id"),
        ("account_id" = Uuid, Path, description = "The active company's offered account"),
    ),
    responses(
        (status = 204, description = "Withdrawn (soft): new uses stop at once, past uses stay; audited in both companies"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner of the active company, as a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No live offer of an account of the active company on this link (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_offer(
    State(sharing): SharingState,
    actor: Actor,
    ApiPath((id, account_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, UseCaseError> {
    RemoveAccountOfferUseCase::new(Sharing::clone(&sharing))
        .handle(
            &actor,
            RemoveAccountOfferRequest {
                link_id: id,
                account_id,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/offered-accounts",
    operation_id = "finance_offered_account_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The live offers to the active company whose two companies still share an owner, by name only (no kind, balance or bank data), ordered by company name, then account name", body = OfferedAccountListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `shared_account:use` (`forbidden`); an owner has it", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_offered(
    State(sharing): SharingState,
    actor: Actor,
) -> Result<Json<OfferedAccountListBody>, UseCaseError> {
    let offers = ListOfferedAccountsUseCase::new(Sharing::clone(&sharing))
        .handle(&actor)
        .await?;
    Ok(Json(OfferedAccountListBody {
        data: offers.into_iter().map(Into::into).collect(),
    }))
}
