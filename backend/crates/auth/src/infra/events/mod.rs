mod assistant_connections;
mod company_purge_requested;
mod company_purged;
mod company_removed;
mod contact_change_requested;
mod user_purged;
mod user_registered;
mod user_removed;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use super::Settings;
use crate::application::usecases::assistant::purge_of::PurgeConnectionsUseCase;
use crate::application::usecases::assistant::revoke_of::RevokeConnectionsUseCase;
use crate::application::usecases::integration_key::purge_of_company::PurgeCompanyKeysUseCase;
use crate::application::usecases::integration_key::revoke_of_company::RevokeCompanyKeysUseCase;
use crate::application::usecases::login_code::send_company_purge_code::SendCompanyPurgeCodeUseCase;
use crate::application::usecases::login_code::send_contact_change_code::SendContactChangeCodeUseCase;
use crate::application::usecases::login_code::send_sign_up_code::SendSignUpCodeUseCase;
use crate::application::usecases::purge_user_credentials::PurgeUserCredentialsUseCase;
use crate::application::usecases::session::end_of_user::EndUserSessionsUseCase;
use crate::infra::database::assistant_repository::PgAssistantRepository;
use crate::infra::database::credential_repository::PgCredentialRepository;
use crate::infra::database::integration_key_repository::PgIntegrationKeyRepository;
use crate::infra::database::login_code_repository::PgLoginCodeRepository;
use crate::infra::database::session_repository::PgSessionRepository;
use assistant_connections::AssistantConnectionsSubscriber;
use company_purge_requested::CompanyPurgeRequestedSubscriber;
use company_purged::CompanyPurgedSubscriber;
use company_removed::CompanyRemovedSubscriber;
use contact_change_requested::ContactChangeRequestedSubscriber;
use user_purged::UserPurgedSubscriber;
use user_registered::UserRegisteredSubscriber;
use user_removed::UserRemovedSubscriber;

pub fn subscribers(pool: PgPool, settings: Settings) -> Vec<Arc<dyn EventSubscriber>> {
    let login_codes = Arc::new(PgLoginCodeRepository::new(pool.clone()));
    let sessions = Arc::new(PgSessionRepository::new(pool.clone()));
    let credentials = Arc::new(PgCredentialRepository::new(pool.clone()));
    let keys = Arc::new(PgIntegrationKeyRepository::new(pool.clone()));
    let assistant = Arc::new(PgAssistantRepository::new(pool));

    vec![
        Arc::new(UserRegisteredSubscriber::new(
            SendSignUpCodeUseCase::new(login_codes.clone(), settings.code_secret.clone()),
            settings.clone(),
        )),
        Arc::new(ContactChangeRequestedSubscriber::new(
            SendContactChangeCodeUseCase::new(login_codes.clone(), settings.code_secret.clone()),
            settings.clone(),
        )),
        Arc::new(CompanyPurgeRequestedSubscriber::new(
            SendCompanyPurgeCodeUseCase::new(login_codes, settings.code_secret.clone()),
            settings,
        )),
        Arc::new(UserRemovedSubscriber::new(EndUserSessionsUseCase::new(
            sessions,
        ))),
        Arc::new(UserPurgedSubscriber::new(PurgeUserCredentialsUseCase::new(
            credentials,
        ))),
        Arc::new(CompanyRemovedSubscriber::new(
            RevokeCompanyKeysUseCase::new(keys.clone()),
        )),
        Arc::new(CompanyPurgedSubscriber::new(PurgeCompanyKeysUseCase::new(
            keys,
        ))),
        Arc::new(AssistantConnectionsSubscriber::company_assistant_disabled(
            RevokeConnectionsUseCase::new(assistant.clone()),
        )),
        Arc::new(AssistantConnectionsSubscriber::company_removed(
            RevokeConnectionsUseCase::new(assistant.clone()),
        )),
        Arc::new(AssistantConnectionsSubscriber::user_removed(
            RevokeConnectionsUseCase::new(assistant.clone()),
        )),
        Arc::new(AssistantConnectionsSubscriber::company_purged(
            PurgeConnectionsUseCase::new(assistant.clone()),
        )),
        Arc::new(AssistantConnectionsSubscriber::user_purged(
            PurgeConnectionsUseCase::new(assistant),
        )),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

    fn settings() -> Settings {
        Settings {
            code_secret: CodeSecret::new(&[7; 32]).unwrap(),
            log_codes: false,
        }
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_auth_consumes_in_this_release() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();

        let registered: Vec<(&str, &str)> = subscribers(pool, settings())
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                ("auth.UserRegistered", "UserRegistered"),
                ("auth.ContactChangeRequested", "ContactChangeRequested"),
                ("auth.CompanyPurgeRequested", "CompanyPurgeRequested"),
                ("auth.UserRemoved", "UserRemoved"),
                ("auth.UserPurged", "UserPurged"),
                ("auth.CompanyRemoved", "CompanyRemoved"),
                ("auth.CompanyPurged", "CompanyPurged"),
                (
                    "auth.assistant.CompanyAssistantDisabled",
                    "CompanyAssistantDisabled"
                ),
                ("auth.assistant.CompanyRemoved", "CompanyRemoved"),
                ("auth.assistant.UserRemoved", "UserRemoved"),
                ("auth.assistant.CompanyPurged", "CompanyPurged"),
                ("auth.assistant.UserPurged", "UserPurged"),
            ]
        );
    }

    #[tokio::test]
    async fn every_subscriber_is_named_after_the_module_and_its_event() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();

        for subscriber in subscribers(pool, settings()) {
            assert!(
                [
                    format!("auth.{}", subscriber.event_type()),
                    format!("auth.assistant.{}", subscriber.event_type()),
                ]
                .contains(&subscriber.name().to_string()),
                "{}",
                subscriber.name()
            );
        }
    }
}
