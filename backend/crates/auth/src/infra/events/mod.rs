mod company_removed;
mod user_purge_requested;
mod user_purged;
mod user_registered;
mod user_removed;

use std::error::Error;
use std::sync::Arc;

use shared_kernel::events::{Event, EventEnvelope, EventSubscriber};
use sqlx::PgPool;

use crate::application::config::AuthConfig;
use crate::application::usecases::integration_key::revoke_company_keys::RevokeCompanyKeysUseCase;
use crate::application::usecases::login_code::send_sign_up_code::SendSignUpCodeUseCase;
use crate::application::usecases::login_code::send_user_purge_code::SendUserPurgeCodeUseCase;
use crate::application::usecases::session::end_user_sessions::EndUserSessionsUseCase;
use crate::application::usecases::session::purge_user_data::PurgeUserDataUseCase;
use crate::infra::database::integration_key_repository::PgIntegrationKeyRepository;
use crate::infra::database::login_code_repository::PgLoginCodeRepository;
use crate::infra::database::session_repository::PgSessionRepository;

pub(crate) fn subscribers(pool: PgPool, config: AuthConfig) -> Vec<Arc<dyn EventSubscriber>> {
    let sessions = Arc::new(PgSessionRepository::new(pool.clone()));
    let codes = Arc::new(PgLoginCodeRepository::new(pool.clone()));
    vec![
        Arc::new(user_registered::UserRegisteredSubscriber::new(
            SendSignUpCodeUseCase::new(codes.clone(), config.clone()),
        )),
        Arc::new(user_purge_requested::UserPurgeRequestedSubscriber::new(
            SendUserPurgeCodeUseCase::new(codes, config),
        )),
        Arc::new(user_removed::UserRemovedSubscriber::new(
            EndUserSessionsUseCase::new(sessions.clone()),
        )),
        Arc::new(user_purged::UserPurgedSubscriber::new(
            PurgeUserDataUseCase::new(sessions),
        )),
        Arc::new(company_removed::CompanyRemovedSubscriber::new(
            RevokeCompanyKeysUseCase::new(Arc::new(PgIntegrationKeyRepository::new(pool))),
        )),
    ]
}

pub(crate) fn decode<E: Event>(event: &EventEnvelope) -> Result<E, Box<dyn Error + Send + Sync>> {
    event
        .decode::<E>()
        .map_err(|_| format!("invalid {} payload", E::TYPE).into())
}
