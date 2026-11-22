pub(crate) mod cookie;
pub(crate) mod extensions;
mod integration_keys;
mod login_codes;
mod sessions;
mod state;
mod user_purge_confirmations;

use std::sync::Arc;

use axum::Router;
use axum::routing::{delete, get, post};
use shared_kernel::PageMeta;
use shared_kernel::http::{ErrorBody, ErrorDetail};
use shared_kernel::value_objects::PermissionKinds;
use sqlx::PgPool;
use utoipa::OpenApi;

use crate::application::config::AuthConfig;
use crate::application::ports::user_directory::UserDirectory;
pub(crate) use state::UseCases;

#[derive(OpenApi)]
#[openapi(
    paths(
        login_codes::register_login_code,
        sessions::register_session,
        sessions::list_sessions,
        sessions::remove_all_sessions,
        sessions::remove_current_session,
        sessions::remove_session,
        user_purge_confirmations::confirm_user_purge,
        integration_keys::register_integration_key,
        integration_keys::list_integration_keys,
        integration_keys::get_integration_key,
        integration_keys::update_integration_key,
        integration_keys::remove_integration_key,
    ),
    components(schemas(
        ErrorBody,
        ErrorDetail,
        PageMeta,
        login_codes::RegisterLoginCodeBody,
        sessions::RegisterSessionBody,
        sessions::SessionData,
        sessions::SessionResponse,
        sessions::SessionListResponse,
        sessions::EndedSessionsData,
        sessions::EndedSessionsResponse,
        user_purge_confirmations::ConfirmUserPurgeBody,
        user_purge_confirmations::UserPurgeConfirmationData,
        user_purge_confirmations::UserPurgeConfirmationResponse,
        integration_keys::RegisterIntegrationKeyBody,
        integration_keys::UpdateIntegrationKeyBody,
        integration_keys::IntegrationKeyData,
        integration_keys::IntegrationKeyResponse,
        integration_keys::IntegrationKeyListResponse,
        integration_keys::NewIntegrationKeyResponse,
    )),
    tags((name = "auth", description = "Login, sessões e chaves de integração"))
)]
pub struct ApiDoc;

pub(crate) fn router(
    pool: PgPool,
    users: Arc<dyn UserDirectory>,
    permission_catalog: Arc<[&'static str]>,
    permission_kinds: PermissionKinds,
    config: AuthConfig,
) -> Router {
    routes(UseCases::build(
        pool,
        users,
        permission_catalog,
        permission_kinds,
        config,
    ))
}

pub(crate) fn routes(usecases: UseCases) -> Router {
    Router::new()
        .route("/auth/codes", post(login_codes::register_login_code))
        .route(
            "/auth/sessions",
            post(sessions::register_session)
                .get(sessions::list_sessions)
                .delete(sessions::remove_all_sessions),
        )
        .route(
            "/auth/sessions/current",
            delete(sessions::remove_current_session),
        )
        .route("/auth/sessions/{id}", delete(sessions::remove_session))
        .route(
            "/auth/user-purge-confirmations",
            post(user_purge_confirmations::confirm_user_purge),
        )
        .route(
            "/integration-keys",
            post(integration_keys::register_integration_key)
                .get(integration_keys::list_integration_keys),
        )
        .route(
            "/integration-keys/{id}",
            get(integration_keys::get_integration_key)
                .patch(integration_keys::update_integration_key)
                .delete(integration_keys::remove_integration_key),
        )
        .with_state(Arc::new(usecases))
}

#[cfg(test)]
mod tests;
