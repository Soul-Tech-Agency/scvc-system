use std::sync::Arc;

use shared_kernel::value_objects::PermissionKinds;
use sqlx::PgPool;

use crate::application::config::AuthConfig;
use crate::application::ports::user_directory::UserDirectory;
use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::application::usecases::integration_key::get::GetIntegrationKeyUseCase;
use crate::application::usecases::integration_key::list::ListIntegrationKeysUseCase;
use crate::application::usecases::integration_key::register::RegisterIntegrationKeyUseCase;
use crate::application::usecases::integration_key::remove::RemoveIntegrationKeyUseCase;
use crate::application::usecases::integration_key::update::UpdateIntegrationKeyUseCase;
use crate::application::usecases::login_code::confirm_user_purge::ConfirmUserPurgeUseCase;
use crate::application::usecases::login_code::register::RegisterLoginCodeUseCase;
use crate::application::usecases::session::list::ListSessionsUseCase;
use crate::application::usecases::session::register::RegisterSessionUseCase;
use crate::application::usecases::session::remove::RemoveSessionUseCase;
use crate::application::usecases::session::remove_all::RemoveAllSessionsUseCase;
use crate::infra::database::integration_key_repository::PgIntegrationKeyRepository;
use crate::infra::database::login_code_repository::PgLoginCodeRepository;
use crate::infra::database::session_repository::PgSessionRepository;

pub(crate) struct UseCases {
    pub(crate) register_login_code: RegisterLoginCodeUseCase,
    pub(crate) confirm_user_purge: ConfirmUserPurgeUseCase,
    pub(crate) register_session: RegisterSessionUseCase,
    pub(crate) list_sessions: ListSessionsUseCase,
    pub(crate) remove_session: RemoveSessionUseCase,
    pub(crate) remove_all_sessions: RemoveAllSessionsUseCase,
    pub(crate) register_integration_key: RegisterIntegrationKeyUseCase,
    pub(crate) list_integration_keys: ListIntegrationKeysUseCase,
    pub(crate) get_integration_key: GetIntegrationKeyUseCase,
    pub(crate) update_integration_key: UpdateIntegrationKeyUseCase,
    pub(crate) remove_integration_key: RemoveIntegrationKeyUseCase,
}

impl UseCases {
    pub(crate) fn build(
        pool: PgPool,
        users: Arc<dyn UserDirectory>,
        permission_catalog: Arc<[&'static str]>,
        permission_kinds: PermissionKinds,
        config: AuthConfig,
    ) -> Self {
        Self::with(
            users,
            Arc::new(PgLoginCodeRepository::new(pool.clone())),
            Arc::new(PgSessionRepository::new(pool.clone())),
            Arc::new(PgIntegrationKeyRepository::new(pool)),
            permission_catalog,
            permission_kinds,
            config,
        )
    }

    pub(crate) fn with(
        users: Arc<dyn UserDirectory>,
        codes: Arc<dyn LoginCodeRepository>,
        sessions: Arc<dyn SessionRepository>,
        keys: Arc<dyn IntegrationKeyRepository>,
        permission_catalog: Arc<[&'static str]>,
        permission_kinds: PermissionKinds,
        config: AuthConfig,
    ) -> Self {
        Self {
            register_login_code: RegisterLoginCodeUseCase::new(
                users.clone(),
                codes.clone(),
                config.clone(),
            ),
            confirm_user_purge: ConfirmUserPurgeUseCase::new(codes.clone(), config.clone()),
            register_session: RegisterSessionUseCase::new(users, codes, sessions.clone(), config),
            list_sessions: ListSessionsUseCase::new(sessions.clone()),
            remove_session: RemoveSessionUseCase::new(sessions.clone()),
            remove_all_sessions: RemoveAllSessionsUseCase::new(sessions),
            register_integration_key: RegisterIntegrationKeyUseCase::new(
                keys.clone(),
                permission_catalog.clone(),
                permission_kinds.clone(),
            ),
            list_integration_keys: ListIntegrationKeysUseCase::new(keys.clone()),
            get_integration_key: GetIntegrationKeyUseCase::new(keys.clone()),
            update_integration_key: UpdateIntegrationKeyUseCase::new(
                keys.clone(),
                permission_catalog,
                permission_kinds,
            ),
            remove_integration_key: RemoveIntegrationKeyUseCase::new(keys),
        }
    }
}
