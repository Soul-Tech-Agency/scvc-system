mod assistant;
mod assistant_confirmation;

pub use assistant_confirmation::ApprovalRequired;
mod integration_key;
mod login_code;
mod session;

use std::net::IpAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::HeaderName;
use axum::http::header::{CACHE_CONTROL, PRAGMA};
use axum::routing::{delete, get, post};
use serde::Deserialize;
use shared_kernel::DomainError;
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{IntoParams, Modify, OpenApi};
use uuid::Uuid;

use super::{AssistantSettings, Settings};
use crate::application::gateways::client_metadata::ClientMetadataGateway;
use crate::application::ports::assistant_companies::AssistantCompanyDirectory;
use crate::application::ports::user_directory::UserDirectory;
use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::application::usecases::assistant::AssistantPolicy;
use crate::application::usecases::assistant::approval::{
    DecideConfirmationUseCase, GetConfirmationUseCase,
};
use crate::application::usecases::assistant::decide::DecideAuthorizationUseCase;
use crate::application::usecases::assistant::get_authorization::GetAuthorizationUseCase;
use crate::application::usecases::assistant::issue_confirmation::IssueConfirmationUseCase;
use crate::application::usecases::assistant::list_connections::ListConnectionsUseCase;
use crate::application::usecases::assistant::remove_company::RemoveCompanyUseCase;
use crate::application::usecases::assistant::remove_connection::RemoveConnectionUseCase;
use crate::application::usecases::assistant::revoke_token::RevokeTokenUseCase;
use crate::application::usecases::assistant::start_authorization::StartAuthorizationUseCase;
use crate::application::usecases::assistant::token::TokenUseCase;
use crate::application::usecases::integration_key::get::GetIntegrationKeyUseCase;
use crate::application::usecases::integration_key::list::ListIntegrationKeysUseCase;
use crate::application::usecases::integration_key::register::RegisterIntegrationKeyUseCase;
use crate::application::usecases::integration_key::remove::RemoveIntegrationKeyUseCase;
use crate::application::usecases::integration_key::update::UpdateIntegrationKeyUseCase;
use crate::application::usecases::lockout_protection::{
    LOCKOUT_PROTECTION_ACTIVE, LockoutProtection,
};
use crate::application::usecases::login_code::confirm_company_purge::ConfirmCompanyPurgeUseCase;
use crate::application::usecases::login_code::confirm_contact_change::ConfirmContactChangeUseCase;
use crate::application::usecases::login_code::register::RegisterLoginCodeUseCase;
use crate::application::usecases::session::list::ListSessionsUseCase;
use crate::application::usecases::session::register::RegisterSessionUseCase;
use crate::application::usecases::session::remove::RemoveSessionUseCase;
use crate::application::usecases::session::remove_all::RemoveAllSessionsUseCase;
use crate::enterprise::value_objects::redirect_allow_list::RedirectAllowList;
use crate::enterprise::value_objects::secret::SecretHash;
use crate::infra::database::assistant_confirmation_repository::PgAssistantConfirmationRepository;
use crate::infra::database::assistant_repository::PgAssistantRepository;
use crate::infra::database::integration_key_repository::PgIntegrationKeyRepository;
use crate::infra::database::login_activity_repository::PgLoginActivityRepository;
use crate::infra::database::login_code_repository::PgLoginCodeRepository;
use crate::infra::database::session_repository::PgSessionRepository;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub IpAddr);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentSession(pub Uuid);

const NO_STORE: [(HeaderName, &str); 2] = [(CACHE_CONTROL, "no-store"), (PRAGMA, "no-cache")];

const REDACTED: &str = "[redacted]";

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

struct UseCases {
    settings: Settings,
    register_login_code: RegisterLoginCodeUseCase,
    confirm_contact_change: ConfirmContactChangeUseCase,
    confirm_company_purge: ConfirmCompanyPurgeUseCase,
    register_session: RegisterSessionUseCase,
    list_sessions: ListSessionsUseCase,
    remove_session: RemoveSessionUseCase,
    remove_all_sessions: RemoveAllSessionsUseCase,
    register_integration_key: RegisterIntegrationKeyUseCase,
    list_integration_keys: ListIntegrationKeysUseCase,
    get_integration_key: GetIntegrationKeyUseCase,
    update_integration_key: UpdateIntegrationKeyUseCase,
    remove_integration_key: RemoveIntegrationKeyUseCase,
}

type AuthState = axum::extract::State<Arc<UseCases>>;

pub fn router(
    pool: PgPool,
    permission_catalog: Arc<[&'static str]>,
    settings: Settings,
    user_directory: Arc<dyn UserDirectory>,
) -> Router {
    let active = LOCKOUT_PROTECTION_ACTIVE;
    router_with(pool, permission_catalog, settings, user_directory, active)
}

fn router_with(
    pool: PgPool,
    permission_catalog: Arc<[&'static str]>,
    settings: Settings,
    user_directory: Arc<dyn UserDirectory>,
    lockout_protection: bool,
) -> Router {
    let login_codes: Arc<dyn LoginCodeRepository> = Arc::new(
        PgLoginCodeRepository::new(pool.clone()).with_lockout_protection(lockout_protection),
    );
    let sessions: Arc<dyn SessionRepository> = Arc::new(PgSessionRepository::new(pool.clone()));
    let lockout_protection = lockout_protection.then(|| {
        Arc::new(LockoutProtection::new(
            Arc::new(PgLoginActivityRepository::new(pool.clone())),
            sessions.clone(),
            settings.code_secret.clone(),
        ))
    });
    let keys: Arc<dyn IntegrationKeyRepository> = Arc::new(PgIntegrationKeyRepository::new(pool));

    let usecases = UseCases {
        register_login_code: RegisterLoginCodeUseCase::new(
            login_codes.clone(),
            user_directory.clone(),
            settings.code_secret.clone(),
        )
        .protected_by(lockout_protection.clone()),
        confirm_contact_change: ConfirmContactChangeUseCase::new(
            login_codes.clone(),
            sessions.clone(),
            settings.code_secret.clone(),
        )
        .protected_by(lockout_protection.clone()),
        confirm_company_purge: ConfirmCompanyPurgeUseCase::new(
            login_codes.clone(),
            settings.code_secret.clone(),
        )
        .protected_by(lockout_protection.clone()),
        register_session: RegisterSessionUseCase::new(
            login_codes,
            sessions.clone(),
            user_directory,
            settings.code_secret.clone(),
        )
        .protected_by(lockout_protection),
        list_sessions: ListSessionsUseCase::new(sessions.clone()),
        remove_session: RemoveSessionUseCase::new(sessions.clone()),
        remove_all_sessions: RemoveAllSessionsUseCase::new(sessions),
        register_integration_key: RegisterIntegrationKeyUseCase::new(
            keys.clone(),
            permission_catalog.clone(),
        ),
        list_integration_keys: ListIntegrationKeysUseCase::new(keys.clone()),
        get_integration_key: GetIntegrationKeyUseCase::new(keys.clone()),
        update_integration_key: UpdateIntegrationKeyUseCase::new(keys.clone(), permission_catalog),
        remove_integration_key: RemoveIntegrationKeyUseCase::new(keys),
        settings,
    };

    Router::new()
        .route("/auth/codes", post(login_code::register))
        .route(
            "/auth/contact-changes",
            post(login_code::confirm_contact_change),
        )
        .route(
            "/auth/company-purge-confirmations",
            post(login_code::confirm_company_purge),
        )
        .route(
            "/auth/sessions",
            post(session::register)
                .get(session::list)
                .delete(session::remove_all),
        )
        .route("/auth/sessions/current", delete(session::remove_current))
        .route("/auth/sessions/{id}", delete(session::remove))
        .route(
            "/integration-keys",
            post(integration_key::register).get(integration_key::list),
        )
        .route(
            "/integration-keys/{id}",
            get(integration_key::get)
                .patch(integration_key::update)
                .delete(integration_key::remove),
        )
        .with_state(Arc::new(usecases))
}

const MIN_INTROSPECTION_SECRET: usize = 32;
const TOKEN_BODY_LIMIT: usize = 16 * 1024;

pub fn assistant_router(
    pool: PgPool,
    settings: AssistantSettings,
    companies: Arc<dyn AssistantCompanyDirectory>,
    client_metadata: Arc<dyn ClientMetadataGateway>,
) -> Result<Router, DomainError> {
    if settings.introspection_secret.len() < MIN_INTROSPECTION_SECRET {
        return Err(DomainError::Invalid {
            field: "introspection_secret",
            message: "O segredo de introspecção precisa de ao menos 32 caracteres.".to_string(),
        });
    }
    let policy = AssistantPolicy {
        issuer: settings.issuer.trim_end_matches('/').to_string(),
        app_url: settings.app_url.trim_end_matches('/').to_string(),
        resource: settings.resource,
        redirects: RedirectAllowList::new(&settings.redirect_uris)?,
        multi_company: settings.multi_company,
    };
    let repository: Arc<dyn AssistantRepository> =
        Arc::new(PgAssistantRepository::new(pool.clone()));

    let usecases = assistant::AssistantUseCases {
        introspection_secret: SecretHash::of(&settings.introspection_secret),
        pool: pool.clone(),
        start_authorization: StartAuthorizationUseCase::new(
            repository.clone(),
            client_metadata,
            policy.clone(),
        ),
        get_authorization: GetAuthorizationUseCase::new(
            repository.clone(),
            companies.clone(),
            settings.multi_company,
        ),
        decide_authorization: DecideAuthorizationUseCase::new(
            repository.clone(),
            companies.clone(),
            policy.clone(),
        ),
        token: TokenUseCase::new(repository.clone(), companies.clone()),
        revoke_token: RevokeTokenUseCase::new(repository.clone()),
        list_connections: ListConnectionsUseCase::new(repository.clone(), companies.clone()),
        remove_connection: RemoveConnectionUseCase::new(repository.clone(), companies.clone()),
        remove_company: RemoveCompanyUseCase::new(repository, companies.clone()),
        issue_confirmation: IssueConfirmationUseCase::new(Arc::new(
            PgAssistantConfirmationRepository::new(pool.clone()),
        )),
        get_confirmation: GetConfirmationUseCase::new(
            Arc::new(PgAssistantConfirmationRepository::new(pool.clone())),
            companies.clone(),
        ),
        decide_confirmation: DecideConfirmationUseCase::new(
            Arc::new(PgAssistantConfirmationRepository::new(pool.clone())),
            companies.clone(),
        ),
        policy,
    };

    Ok(Router::new()
        .route(
            "/.well-known/oauth-authorization-server",
            get(assistant::metadata),
        )
        .route("/oauth/authorize", get(assistant::authorize))
        .route(
            "/oauth/token",
            post(assistant::token).layer(DefaultBodyLimit::max(TOKEN_BODY_LIMIT)),
        )
        .route(
            "/oauth/revoke",
            post(assistant::revoke).layer(DefaultBodyLimit::max(TOKEN_BODY_LIMIT)),
        )
        .route("/oauth/introspect", post(assistant::introspect))
        .route(
            "/auth/assistant/authorizations/{id}",
            get(assistant::get_authorization),
        )
        .route(
            "/auth/assistant/authorizations/{id}/consent",
            post(assistant::consent),
        )
        .route(
            "/auth/assistant/authorizations/{id}/deny",
            post(assistant::deny),
        )
        .route("/assistant-connections", get(assistant::list_connections))
        .route(
            "/assistant-connections/{id}",
            delete(assistant::remove_connection),
        )
        .route(
            "/assistant-connections/{id}/companies/{row_id}",
            delete(assistant::remove_company),
        )
        .route(
            "/assistant/confirmations",
            post(assistant_confirmation::register),
        )
        .route(
            "/assistant/confirmations/{id}",
            get(assistant_confirmation::get),
        )
        .route(
            "/assistant/confirmations/{id}/approve",
            post(assistant_confirmation::approve),
        )
        .route(
            "/assistant/confirmations/{id}/refuse",
            post(assistant_confirmation::refuse),
        )
        .with_state(Arc::new(usecases)))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        login_code::register,
        login_code::confirm_contact_change,
        login_code::confirm_company_purge,
        session::register,
        session::list,
        session::remove_current,
        session::remove,
        session::remove_all,
        integration_key::register,
        integration_key::list,
        integration_key::get,
        integration_key::update,
        integration_key::remove,
        assistant::metadata,
        assistant::authorize,
        assistant::token,
        assistant::revoke,
        assistant::introspect,
        assistant::get_authorization,
        assistant::consent,
        assistant::deny,
        assistant::list_connections,
        assistant::remove_connection,
        assistant::remove_company,
        assistant_confirmation::register,
        assistant_confirmation::get,
        assistant_confirmation::approve,
        assistant_confirmation::refuse,
    ),
    components(schemas(
        login_code::RegisterLoginCodeBody,
        login_code::CodeRequestedData,
        login_code::CodeRequestedBody,
        login_code::ConfirmEmailBody,
        login_code::ConfirmPhoneBody,
        login_code::ConfirmContactChangeBody,
        login_code::ConfirmedContactChangeData,
        login_code::ConfirmedContactChangeBody,
        login_code::ConfirmCompanyPurgeBody,
        login_code::ConfirmedCompanyPurgeData,
        login_code::ConfirmedCompanyPurgeBody,
        shared_kernel::value_objects::Channel,
        session::RegisterSessionBody,
        session::SessionData,
        session::SessionBody,
        session::SessionListBody,
        session::EndedSessionsBody,
        integration_key::RegisterIntegrationKeyBody,
        integration_key::UpdateIntegrationKeyBody,
        integration_key::IntegrationKeyData,
        integration_key::IntegrationKeyBody,
        integration_key::NewIntegrationKeyBody,
        integration_key::IntegrationKeyListBody,
        assistant_confirmation::ConfirmationItemBody,
        assistant_confirmation::IssueConfirmationBody,
        assistant_confirmation::ConfirmationItemData,
        assistant_confirmation::ConfirmationData,
        assistant_confirmation::ConfirmationBody,
        assistant_confirmation::ConfirmationApprovalData,
        assistant_confirmation::PendingConfirmationData,
        assistant_confirmation::PendingConfirmationBody,
        assistant_confirmation::DecidedConfirmationData,
        assistant_confirmation::DecidedConfirmationBody,
        assistant::AuthorizationServerMetadata,
        assistant::OAuthError,
        assistant::TokenForm,
        assistant::TokenBody,
        assistant::RevokeForm,
        assistant::IntrospectForm,
        assistant::IntrospectionBody,
        assistant::IntrospectionCompany,
        assistant::AuthorizationClient,
        assistant::AuthorizationCompany,
        assistant::AuthorizationData,
        assistant::AuthorizationBody,
        assistant::ReplacedCompany,
        assistant::ReplacedConnection,
        assistant::ConsentBody,
        assistant::ConsentCompany,
        assistant::ConsentCompanies,
        assistant::RedirectData,
        assistant::RedirectBody,
        assistant::ConnectionData,
        assistant::ConnectionCompanyData,
        assistant::ConnectionListBody,
        assistant::ConnectionBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "auth", description = "Access codes, sessions, integration keys, and the AI assistant's authorization server"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

const COMPANY_PATHS: [&str; 4] = [
    "/integration-keys",
    "/integration-keys/{id}",
    "/assistant-connections",
    "/assistant-connections/{id}",
];

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for (path, item) in openapi.paths.paths.iter_mut() {
            if !COMPANY_PATHS.contains(&path.as_str()) {
                continue;
            }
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::Duration;

    use axum::body::{Body, to_bytes};
    use axum::http::header::{COOKIE, SET_COOKIE};
    use axum::http::{HeaderMap, Method, Request, StatusCode};
    use serde_json::{Value, json};
    use shared_kernel::{Actor, Caller, CallerKind};
    use sqlx::postgres::PgPoolOptions;
    use tower::ServiceExt;

    use super::*;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::ports::user_directory::DirectoryUser;
    use crate::application::repositories::traits::login_activity_repository::LoginActivityRepository;
    use crate::application::usecases::fixtures::{
        CATALOG, OFFICE, directory_user, tries_from, tries_on,
    };
    use crate::enterprise::entities::login_activity::LoginActivity;
    use crate::enterprise::value_objects::contact::Contact;
    use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
    use crate::infra::database::queries::{authenticate_key, authenticate_session};
    use crate::infra::database::testing::migrate;

    enum As {
        Anonymous,
        User(Uuid, Option<Uuid>),
        Owner(Uuid, Uuid),
        Member(Uuid, Uuid, &'static [&'static str]),
        Integration(Uuid, Uuid),
    }

    struct Reply {
        status: StatusCode,
        cookie: Option<String>,
        headers: HeaderMap,
        body: Value,
    }

    fn app(pool: &PgPool, users: Vec<DirectoryUser>) -> Router {
        router(
            pool.clone(),
            CATALOG.into(),
            Settings {
                code_secret: CodeSecret::new(&[7; 32]).unwrap(),
                log_codes: false,
            },
            Arc::new(FakeUserDirectory::with(users)),
        )
    }

    fn protected_app(pool: &PgPool, users: Vec<DirectoryUser>) -> Router {
        router_with(
            pool.clone(),
            CATALOG.into(),
            Settings {
                code_secret: CodeSecret::new(&[7; 32]).unwrap(),
                log_codes: false,
            },
            Arc::new(FakeUserDirectory::with(users)),
            true,
        )
    }

    async fn send(app: &Router, who: As, method: Method, uri: &str, body: Option<Value>) -> Reply {
        let cookies = "session=ignored-by-the-router";
        send_with_cookies(app, cookies, who, method, uri, body).await
    }

    async fn send_with_cookies(
        app: &Router,
        cookies: &str,
        who: As,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> Reply {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .header("user-agent", "Mozilla/5.0 (test)")
            .header(COOKIE, cookies)
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let extensions = request.extensions_mut();
        extensions.insert(ClientIp("203.0.113.7".parse().unwrap()));
        match who {
            As::Anonymous => {
                extensions.insert(Caller::new(None, CallerKind::Anonymous));
            }
            As::User(user_id, session_id) => {
                extensions.insert(Caller::new(None, CallerKind::User(user_id)));
                if let Some(session_id) = session_id {
                    extensions.insert(CurrentSession(session_id));
                }
            }
            As::Owner(user_id, company_id) => {
                extensions.insert(Caller::new(None, CallerKind::User(user_id)));
                extensions.insert(Actor::user(
                    None,
                    user_id,
                    company_id,
                    true,
                    BTreeSet::new(),
                ));
            }
            As::Member(user_id, company_id, granted) => {
                extensions.insert(Caller::new(None, CallerKind::User(user_id)));
                extensions.insert(Actor::user(
                    None,
                    user_id,
                    company_id,
                    false,
                    granted.iter().map(|value| value.to_string()).collect(),
                ));
            }
            As::Integration(key_id, company_id) => {
                extensions.insert(Caller::new(None, CallerKind::Integration(key_id)));
                extensions.insert(Actor::integration(
                    None,
                    key_id,
                    company_id,
                    BTreeSet::from([
                        "integration_key:create".to_string(),
                        "integration_key:read".to_string(),
                        "integration_key:update".to_string(),
                        "integration_key:delete".to_string(),
                    ]),
                ));
            }
        }

        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let cookie = response
            .headers()
            .get(SET_COOKIE)
            .map(|value| value.to_str().unwrap().to_string());
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Reply {
            status,
            cookie,
            headers,
            body,
        }
    }

    async fn last_code(pool: &PgPool, contact: &str) -> String {
        let destination = Contact::parse(contact).unwrap();
        let payload: Value = sqlx::query_scalar(
            "SELECT payload FROM outbox.events
             WHERE event_type = 'LoginCodeRequested'
               AND payload->'payload'->>'destination' = $1
             ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(destination.as_str())
        .fetch_one(pool)
        .await
        .unwrap();
        payload["payload"]["code"].as_str().unwrap().to_string()
    }

    fn token_of(cookie: &str) -> String {
        cookie
            .strip_prefix("session=")
            .and_then(|rest| rest.split(';').next())
            .unwrap()
            .to_string()
    }

    async fn logged_in(pool: &PgPool, app: &Router, contact: &str) -> (String, Value) {
        let asked = send(
            app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": contact })),
        )
        .await;
        assert_eq!(asked.status, StatusCode::ACCEPTED);
        let code = last_code(pool, contact).await;
        let reply = send(
            app,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": contact, "code": code })),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        (token_of(&reply.cookie.unwrap()), reply.body)
    }

    #[sqlx::test(migrations = false)]
    async fn asking_for_a_code_answers_202_with_the_same_body_whether_the_contact_exists_or_not(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let app = app(
            &pool,
            vec![directory_user("ana@example.com", "+5514999999999", true)],
        );

        let known = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ana@example.com" })),
        )
        .await;
        let unknown = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ninguem@example.com" })),
        )
        .await;
        let limited = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ana@example.com" })),
        )
        .await;

        for reply in [&known, &unknown, &limited] {
            assert_eq!(reply.status, StatusCode::ACCEPTED);
            assert_eq!(reply.body, json!({ "data": { "status": "accepted" } }));
        }
        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(codes, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn ac12_ac16_unproven_and_wrong_channel_contacts_answer_like_an_unknown_one(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let unproven = DirectoryUser {
            email_proven: false,
            confirmation_channel: Some(shared_kernel::value_objects::Channel::WhatsApp),
            ..directory_user("jose@example.com", "+5514999999999", true)
        };
        let whatsapp_sign_up = DirectoryUser {
            confirmation_channel: Some(shared_kernel::value_objects::Channel::WhatsApp),
            ..directory_user("pedro@example.com", "+5514988888888", false)
        };
        let email_sign_up = directory_user("bia@example.com", "+5514977777777", false);
        let unproven_phone = DirectoryUser {
            phone_proven: false,
            ..directory_user("maria@example.com", "+5514966665555", true)
        };
        let app = app(
            &pool,
            vec![unproven, whatsapp_sign_up, email_sign_up, unproven_phone],
        );
        let hidden = [
            "ninguem@example.com",
            "jose@example.com",
            "pedro@example.com",
            "+55 14 97777-7777",
            "+55 14 96666-5555",
        ];

        let mut asked = Vec::new();
        let mut tried = Vec::new();
        for contact in hidden {
            asked.push(
                send(
                    &app,
                    As::Anonymous,
                    Method::POST,
                    "/auth/codes",
                    Some(json!({ "contact": contact })),
                )
                .await,
            );
            tried.push(
                send(
                    &app,
                    As::Anonymous,
                    Method::POST,
                    "/auth/sessions",
                    Some(json!({ "contact": contact, "code": "123456" })),
                )
                .await,
            );
        }

        for reply in &asked {
            assert_eq!(reply.status, StatusCode::ACCEPTED);
            assert_eq!(reply.body, asked[0].body);
        }
        for reply in &tried {
            assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(reply.body, tried[0].body);
            assert!(reply.cookie.is_none());
        }
        assert_eq!(tried[0].body["error"]["code"], "invalid_code");
        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(codes, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn ac16_a_whatsapp_sign_up_code_typed_with_its_email_is_invalid_and_counts_no_try(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let pedro = DirectoryUser {
            confirmation_channel: Some(shared_kernel::value_objects::Channel::WhatsApp),
            ..directory_user("pedro@example.com", "+5514988888888", false)
        };
        let app = app(&pool, vec![pedro]);
        send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "+55 14 98888-8888" })),
        )
        .await;
        let code = last_code(&pool, "+55 14 98888-8888").await;

        let by_email = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": "pedro@example.com", "code": code })),
        )
        .await;

        assert_eq!(by_email.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(by_email.body["error"]["code"], "invalid_code");
        let attempts: (i16, i64) = sqlx::query_as(
            "SELECT attempts, (SELECT count(*) FROM auth.login_code_attempts) FROM auth.login_codes",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(attempts, (0, 0));
        let by_phone = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": "+55 14 98888-8888", "code": code })),
        )
        .await;
        assert_eq!(by_phone.status, StatusCode::CREATED, "{}", by_phone.body);
    }

    #[sqlx::test(migrations = false)]
    async fn an_invalid_contact_answers_422_on_the_contact_field(pool: PgPool) {
        migrate(&pool).await;

        let reply = send(
            &app(&pool, vec![]),
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ana@" })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["field"], "contact");
    }

    #[sqlx::test(migrations = false)]
    async fn the_right_code_opens_a_session_and_sets_the_cookie(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);

        let (token, body) = logged_in(&pool, &app, "ana@example.com").await;

        assert_eq!(body["data"]["current"], true);
        assert_eq!(body["data"]["ip"], "203.0.113.7");
        assert_eq!(body["data"]["user_agent"], "Mozilla/5.0 (test)");
        assert!(body["data"]["ended_at"].is_null());
        assert!(body["data"].get("token").is_none());
        let identity = authenticate_session(&pool, &token).await.unwrap().unwrap();
        assert_eq!(identity.user_id, user.id);
        assert_eq!(identity.session_id.to_string(), body["data"]["id"]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_cookie_is_http_only_secure_lax_for_the_whole_site_and_lasts_30_days(pool: PgPool) {
        migrate(&pool).await;
        let app = app(
            &pool,
            vec![directory_user("ana@example.com", "+5514999999999", true)],
        );
        send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ana@example.com" })),
        )
        .await;
        let code = last_code(&pool, "ana@example.com").await;

        let reply = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": "ana@example.com", "code": code })),
        )
        .await;

        let cookie = reply.cookie.unwrap();
        assert!(cookie.starts_with("session="));
        for attribute in [
            "HttpOnly",
            "Secure",
            "SameSite=Lax",
            "Path=/",
            "Max-Age=2592000",
        ] {
            assert!(cookie.contains(attribute), "{attribute}");
        }
        assert_eq!(token_of(&cookie).len(), 43);
    }

    fn cookies_of(reply: &Reply) -> Vec<&str> {
        reply
            .headers
            .get_all(SET_COOKIE)
            .iter()
            .map(|cookie| cookie.to_str().unwrap())
            .collect()
    }

    fn device_of(reply: &Reply) -> String {
        let device = cookies_of(reply)
            .into_iter()
            .find_map(|cookie| cookie.strip_prefix("device="))
            .and_then(|rest| rest.split(';').next());
        device.unwrap().to_string()
    }

    async fn login_from(pool: &PgPool, app: &Router, user: &DirectoryUser, cookies: &str) -> Reply {
        let email = user.email.as_ref().unwrap().as_str();
        plant_login_code(pool, user.id, email, "123456").await;
        let reply = send_with_cookies(
            app,
            cookies,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": email, "code": "123456" })),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply
    }

    #[sqlx::test(migrations = false)]
    async fn a_login_also_sets_the_browsers_cookie_for_60_days_and_keeps_only_its_hash(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let ana = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![ana.clone()]);

        let reply = login_from(&pool, &app, &ana, "theme=dark").await;

        let device = device_of(&reply);
        assert_eq!(device.len(), 43);
        let cookies = cookies_of(&reply);
        assert_eq!(cookies.len(), 2, "{cookies:?}");
        assert_eq!(
            cookies[1],
            format!("device={device}; HttpOnly; Secure; SameSite=Lax; Path=/auth; Max-Age=5184000")
        );
        let session = authenticate_session(&pool, &token_of(cookies[0])).await;
        assert_eq!(session.unwrap().unwrap().user_id, ana.id);
        let stored: Option<String> = sqlx::query_scalar("SELECT device_hash FROM auth.sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stored.as_deref(), Some(SecretHash::of(&device).as_str()));
    }

    #[sqlx::test(migrations = false)]
    async fn the_next_login_keeps_the_browsers_cookie_renews_it_and_replaces_a_malformed_one(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let ana = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![ana.clone()]);
        let first = login_from(&pool, &app, &ana, "theme=dark").await;
        let device = device_of(&first);

        let cookies = format!("theme=dark; device={device}; other=1");
        let again = login_from(&pool, &app, &ana, &cookies).await;

        assert_eq!(cookies_of(&again)[1], cookies_of(&first)[1]);
        for malformed in ["", "abc", &device[1..], &format!("{device}A")] {
            let cookies = format!("device={malformed}");
            let replaced = device_of(&login_from(&pool, &app, &ana, &cookies).await);

            assert_eq!(replaced.len(), 43, "{malformed}");
            assert!(!replaced.contains(&device[1..]), "{malformed}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn only_a_login_that_succeeds_sets_the_browsers_cookie(pool: PgPool) {
        migrate(&pool).await;
        let ana = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![ana.clone()]);
        let opened = login_from(&pool, &app, &ana, "theme=dark").await;
        let session = authenticate_session(&pool, &token_of(cookies_of(&opened)[0]))
            .await
            .unwrap()
            .unwrap();
        let cookies = format!("device={}", device_of(&opened));

        for (who, method, uri, body, status) in [
            (
                As::Anonymous,
                Method::POST,
                "/auth/sessions",
                Some(json!({ "contact": "ana@example.com", "code": "000000" })),
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                As::Anonymous,
                Method::POST,
                "/auth/codes",
                Some(json!({ "contact": "ana@example.com" })),
                StatusCode::ACCEPTED,
            ),
            (
                As::User(ana.id, Some(session.session_id)),
                Method::DELETE,
                "/auth/sessions/current",
                None,
                StatusCode::OK,
            ),
        ] {
            let reply = send_with_cookies(&app, &cookies, who, method, uri, body).await;

            assert_eq!(reply.status, status, "{uri}");
            assert!(
                cookies_of(&reply)
                    .iter()
                    .all(|cookie| !cookie.starts_with("device=")),
                "{uri}"
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_sign_up_code_confirms_the_account(pool: PgPool) {
        migrate(&pool).await;
        let user = DirectoryUser {
            confirmation_channel: Some(shared_kernel::value_objects::Channel::WhatsApp),
            ..directory_user("bia@example.com", "+5514988888888", false)
        };
        let app = app(&pool, vec![user.clone()]);

        logged_in(&pool, &app, "+55 14 98888-8888").await;

        let confirmed: Value = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = 'UserConfirmed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(confirmed["payload"]["user_id"], json!(user.id));
        assert_eq!(confirmed["payload"]["channel"], "whatsapp");
    }

    #[sqlx::test(migrations = false)]
    async fn a_wrong_code_answers_422_invalid_code_without_a_cookie(pool: PgPool) {
        migrate(&pool).await;
        let app = app(
            &pool,
            vec![directory_user("ana@example.com", "+5514999999999", true)],
        );
        send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ana@example.com" })),
        )
        .await;
        let code = last_code(&pool, "ana@example.com").await;
        let wrong = if code == "000000" { "111111" } else { "000000" };

        let reply = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": "ana@example.com", "code": wrong })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.body,
            json!({ "error": {
                "code": "invalid_code",
                "message": "Código incorreto ou vencido. Confira os números ou peça um novo código."
            } })
        );
        assert!(reply.cookie.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_sessions_marking_the_current_one(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (first, _) = logged_in(&pool, &app, "ana@example.com").await;
        let (_, second) = logged_in(&pool, &app, "+5514999999999").await;
        let current = authenticate_session(&pool, &first).await.unwrap().unwrap();

        let reply = send(
            &app,
            As::User(user.id, Some(current.session_id)),
            Method::GET,
            "/auth/sessions",
            None,
        )
        .await;

        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body["meta"]["total"], 2);
        let data = reply.body["data"].as_array().unwrap();
        assert_eq!(data[0]["id"], second["data"]["id"]);
        assert_eq!(data[0]["current"], false);
        assert_eq!(data[1]["id"], json!(current.session_id));
        assert_eq!(data[1]["current"], true);
    }

    #[sqlx::test(migrations = false)]
    async fn the_session_routes_need_a_logged_in_user(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);

        for (method, uri) in [
            (Method::GET, "/auth/sessions"),
            (Method::DELETE, "/auth/sessions"),
            (Method::DELETE, "/auth/sessions/current"),
            (
                Method::DELETE,
                "/auth/sessions/0196f0a0-0000-7000-8000-000000000000",
            ),
        ] {
            let reply = send(&app, As::Anonymous, method, uri, None).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn logout_ends_the_current_session_and_clears_the_cookie(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (token, _) = logged_in(&pool, &app, "ana@example.com").await;
        let current = authenticate_session(&pool, &token).await.unwrap().unwrap();

        let reply = send(
            &app,
            As::User(user.id, Some(current.session_id)),
            Method::DELETE,
            "/auth/sessions/current",
            None,
        )
        .await;

        assert_eq!(reply.status, StatusCode::OK);
        assert!(reply.body["data"]["ended_at"].is_string());
        let cookie = reply.cookie.unwrap();
        assert!(cookie.starts_with("session=;"));
        assert!(cookie.contains("Max-Age=0"));
        assert_eq!(authenticate_session(&pool, &token).await.unwrap(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn ending_another_session_keeps_the_cookie_and_the_current_one(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (current_token, _) = logged_in(&pool, &app, "ana@example.com").await;
        let (other_token, other) = logged_in(&pool, &app, "+5514999999999").await;
        let current = authenticate_session(&pool, &current_token)
            .await
            .unwrap()
            .unwrap();
        let other_id = other["data"]["id"].as_str().unwrap();

        let reply = send(
            &app,
            As::User(user.id, Some(current.session_id)),
            Method::DELETE,
            &format!("/auth/sessions/{other_id}"),
            None,
        )
        .await;

        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body["data"]["current"], false);
        assert!(reply.cookie.is_none());
        assert_eq!(
            authenticate_session(&pool, &other_token).await.unwrap(),
            None
        );
        assert!(
            authenticate_session(&pool, &current_token)
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ending_the_current_session_by_its_id_also_clears_the_cookie(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (token, opened) = logged_in(&pool, &app, "ana@example.com").await;
        let current = authenticate_session(&pool, &token).await.unwrap().unwrap();
        let id = opened["data"]["id"].as_str().unwrap();

        let reply = send(
            &app,
            As::User(user.id, Some(current.session_id)),
            Method::DELETE,
            &format!("/auth/sessions/{id}"),
            None,
        )
        .await;

        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body["data"]["current"], true);
        assert!(reply.cookie.unwrap().contains("Max-Age=0"));
        assert_eq!(authenticate_session(&pool, &token).await.unwrap(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_session_of_another_user_is_not_found(pool: PgPool) {
        migrate(&pool).await;
        let app = app(
            &pool,
            vec![directory_user("ana@example.com", "+5514999999999", true)],
        );
        let (_, session) = logged_in(&pool, &app, "ana@example.com").await;
        let id = session["data"]["id"].as_str().unwrap();

        let reply = send(
            &app,
            As::User(Uuid::now_v7(), None),
            Method::DELETE,
            &format!("/auth/sessions/{id}"),
            None,
        )
        .await;

        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = false)]
    async fn ending_all_sessions_ends_the_current_one_too_and_clears_the_cookie(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (first, _) = logged_in(&pool, &app, "ana@example.com").await;
        let (second, _) = logged_in(&pool, &app, "+5514999999999").await;
        let current = authenticate_session(&pool, &first).await.unwrap().unwrap();

        let reply = send(
            &app,
            As::User(user.id, Some(current.session_id)),
            Method::DELETE,
            "/auth/sessions",
            None,
        )
        .await;

        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body["data"].as_array().unwrap().len(), 2);
        assert!(reply.cookie.unwrap().contains("Max-Age=0"));
        for token in [first, second] {
            assert_eq!(authenticate_session(&pool, &token).await.unwrap(), None);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_integration_key_is_shown_once_works_and_stops_when_revoked(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());

        let created = send(
            &app,
            As::Owner(user_id, company_id),
            Method::POST,
            "/integration-keys",
            Some(json!({ "name": "Automação da balança", "permissions": ["ticket:create"] })),
        )
        .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
        let key = created.body["key"].as_str().unwrap().to_string();
        let id = created.body["data"]["id"].as_str().unwrap().to_string();
        assert!(key.starts_with(&format!("{id}.")));
        assert!(key.ends_with(created.body["data"]["last_four"].as_str().unwrap()));
        assert_eq!(created.body["data"]["created_by"], json!(user_id));
        let identity = authenticate_key(&pool, &key).await.unwrap().unwrap();
        assert_eq!(identity.company_id, company_id);

        let fetched = send(
            &app,
            As::Owner(user_id, company_id),
            Method::GET,
            &format!("/integration-keys/{id}"),
            None,
        )
        .await;
        let listed = send(
            &app,
            As::Owner(user_id, company_id),
            Method::GET,
            "/integration-keys",
            None,
        )
        .await;
        for body in [&fetched.body, &listed.body] {
            assert!(!body.to_string().contains(key.split('.').nth(1).unwrap()));
        }
        assert_eq!(listed.body["meta"]["total"], 1);

        let revoked = send(
            &app,
            As::Owner(user_id, company_id),
            Method::DELETE,
            &format!("/integration-keys/{id}"),
            None,
        )
        .await;
        assert_eq!(revoked.status, StatusCode::OK);
        assert!(revoked.body["data"]["revoked_at"].is_string());
        assert_eq!(authenticate_key(&pool, &key).await.unwrap(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_patch_with_an_unknown_field_answers_400(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let created = send(
            &app,
            As::Owner(user_id, company_id),
            Method::POST,
            "/integration-keys",
            Some(json!({ "name": "Balança", "permissions": ["ticket:create"] })),
        )
        .await;
        let id = created.body["data"]["id"].as_str().unwrap();

        let reply = send(
            &app,
            As::Owner(user_id, company_id),
            Method::PATCH,
            &format!("/integration-keys/{id}"),
            Some(json!({ "name": "ERP", "company_id": Uuid::now_v7() })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.body["error"]["code"], "bad_request");
    }

    #[sqlx::test(migrations = false)]
    async fn a_duplicated_key_name_answers_409_with_its_code(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let body = json!({ "name": "Balança", "permissions": ["ticket:create"] });
        send(
            &app,
            As::Owner(user_id, company_id),
            Method::POST,
            "/integration-keys",
            Some(body.clone()),
        )
        .await;

        let reply = send(
            &app,
            As::Owner(user_id, company_id),
            Method::POST,
            "/integration-keys",
            Some(body),
        )
        .await;

        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(
            reply.body,
            json!({ "error": {
                "code": "integration_key_name_in_use",
                "message": "Já existe uma chave de integração com este nome nesta companhia."
            } })
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_save_over_a_changed_key_answers_409_and_changes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let who = || As::Owner(user_id, company_id);
        let created = send(
            &app,
            who(),
            Method::POST,
            "/integration-keys",
            Some(json!({ "name": "Balança", "permissions": ["ticket:create", "ticket:read"] })),
        )
        .await;
        let path = format!(
            "/integration-keys/{}",
            created.body["data"]["id"].as_str().unwrap()
        );
        let save = |name: &str, permissions: serde_json::Value| {
            json!({
                "name": name,
                "permissions": permissions,
                "current_name": "Balança",
                "current_permissions": ["ticket:create", "ticket:read"]
            })
        };

        let first = send(
            &app,
            who(),
            Method::PATCH,
            &path,
            Some(save("Balança", json!(["ticket:create"]))),
        )
        .await;
        let second = send(
            &app,
            who(),
            Method::PATCH,
            &path,
            Some(save("ERP", json!(["ticket:create", "ticket:read"]))),
        )
        .await;
        let read = send(&app, who(), Method::GET, &path, None).await;
        let without = send(
            &app,
            who(),
            Method::PATCH,
            &path,
            Some(json!({ "name": "ERP" })),
        )
        .await;

        assert_eq!(first.status, StatusCode::OK);
        assert_eq!(second.status, StatusCode::CONFLICT);
        assert_eq!(second.body["error"]["code"], "conflict");
        assert!(second.body.get("data").is_none());
        assert_eq!(read.body["data"]["name"], "Balança");
        assert_eq!(read.body["data"]["permissions"], json!(["ticket:create"]));
        assert_eq!(without.status, StatusCode::OK);
    }

    #[sqlx::test(migrations = false)]
    async fn the_key_routes_check_the_permission_and_the_company(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());

        let anonymous = send(&app, As::Anonymous, Method::GET, "/integration-keys", None).await;
        let without_company = send(
            &app,
            As::User(user_id, None),
            Method::GET,
            "/integration-keys",
            None,
        )
        .await;
        let without_permission = send(
            &app,
            As::Member(user_id, company_id, &["partner:read"]),
            Method::GET,
            "/integration-keys",
            None,
        )
        .await;
        let created = send(
            &app,
            As::Owner(user_id, company_id),
            Method::POST,
            "/integration-keys",
            Some(json!({ "name": "Balança", "permissions": ["ticket:create"] })),
        )
        .await;
        let id = created.body["data"]["id"].as_str().unwrap();
        let elsewhere = send(
            &app,
            As::Owner(user_id, Uuid::now_v7()),
            Method::GET,
            &format!("/integration-keys/{id}"),
            None,
        )
        .await;

        assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
        assert_eq!(without_company.status, StatusCode::BAD_REQUEST);
        assert_eq!(without_company.body["error"]["code"], "company_required");
        assert_eq!(without_permission.status, StatusCode::FORBIDDEN);
        assert_eq!(elsewhere.status, StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = false)]
    async fn who_does_not_approve_reads_why_a_key_that_sends_tickets_is_refused(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let body = || Some(json!({ "name": "Balança", "permissions": ["ticket:create"] }));

        let refused = send(
            &app,
            As::Member(
                user_id,
                company_id,
                &["integration_key:create", "ticket:create"],
            ),
            Method::POST,
            "/integration-keys",
            body(),
        )
        .await;
        let created = send(
            &app,
            As::Member(
                user_id,
                company_id,
                &[
                    "integration_key:create",
                    "manual_ticket:manage",
                    "ticket:create",
                ],
            ),
            Method::POST,
            "/integration-keys",
            body(),
        )
        .await;

        assert_eq!(refused.status, StatusCode::FORBIDDEN);
        assert_eq!(
            refused.body,
            json!({ "error": {
                "code": "forbidden",
                "message": "Um ticket enviado por uma chave entra no estoque sem aprovação. Por isso, só um dono ou quem aprova ticket manual pode dar a uma chave a permissão \"Criar\" em Tickets."
            } })
        );
        assert_eq!(created.status, StatusCode::CREATED);
    }

    #[sqlx::test(migrations = false)]
    async fn an_integration_cannot_use_the_session_routes(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (key_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());

        for (method, uri) in [
            (Method::GET, "/auth/sessions"),
            (Method::DELETE, "/auth/sessions"),
            (Method::DELETE, "/auth/sessions/current"),
            (
                Method::DELETE,
                "/auth/sessions/0196f0a0-0000-7000-8000-000000000000",
            ),
        ] {
            let reply = send(&app, As::Integration(key_id, company_id), method, uri, None).await;
            assert_eq!(reply.status, StatusCode::FORBIDDEN, "{uri}");
            assert_eq!(reply.body["error"]["code"], "forbidden", "{uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_integration_never_manages_keys_even_holding_every_key_permission(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (key_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());

        let created = send(
            &app,
            As::Integration(key_id, company_id),
            Method::POST,
            "/integration-keys",
            Some(json!({ "name": "Outra", "permissions": ["ticket:create"] })),
        )
        .await;

        assert_eq!(created.status, StatusCode::FORBIDDEN);
        let keys: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.integration_keys")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(keys, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_lists_reject_pages_out_of_bounds_and_malformed_ones(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (company_id, owner) = (Uuid::now_v7(), user.id);

        for (query, status, field) in [
            (
                "?per_page=101",
                StatusCode::UNPROCESSABLE_ENTITY,
                Some("per_page"),
            ),
            (
                "?per_page=0",
                StatusCode::UNPROCESSABLE_ENTITY,
                Some("per_page"),
            ),
            ("?page=0", StatusCode::UNPROCESSABLE_ENTITY, Some("page")),
            ("?page=abc", StatusCode::BAD_REQUEST, None),
            ("?per_page=-1", StatusCode::BAD_REQUEST, None),
            ("?page=2&per_page=100", StatusCode::OK, None),
        ] {
            let sessions = send(
                &app,
                As::User(owner, None),
                Method::GET,
                &format!("/auth/sessions{query}"),
                None,
            )
            .await;
            let keys = send(
                &app,
                As::Owner(owner, company_id),
                Method::GET,
                &format!("/integration-keys{query}"),
                None,
            )
            .await;

            for reply in [sessions, keys] {
                assert_eq!(reply.status, status, "{query}");
                if let Some(field) = field {
                    assert_eq!(reply.body["error"]["code"], "invalid", "{query}");
                    assert_eq!(reply.body["error"]["field"], field, "{query}");
                }
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_malformed_id_in_the_path_answers_400(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (user_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());

        let session = send(
            &app,
            As::User(user_id, None),
            Method::DELETE,
            "/auth/sessions/not-a-uuid",
            None,
        )
        .await;
        let key = send(
            &app,
            As::Owner(user_id, company_id),
            Method::GET,
            "/integration-keys/not-a-uuid",
            None,
        )
        .await;

        assert_eq!(session.status, StatusCode::BAD_REQUEST);
        assert_eq!(key.status, StatusCode::BAD_REQUEST);
        assert_eq!(key.body["error"]["code"], "bad_request");
    }

    #[sqlx::test(migrations = false)]
    async fn no_response_carries_a_token_a_secret_or_a_hash(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (token, opened) = logged_in(&pool, &app, "ana@example.com").await;
        let session = authenticate_session(&pool, &token).await.unwrap().unwrap();
        let (company_id, key_owner) = (Uuid::now_v7(), Uuid::now_v7());
        let created = send(
            &app,
            As::Owner(key_owner, company_id),
            Method::POST,
            "/integration-keys",
            Some(json!({ "name": "Balança", "permissions": ["ticket:create"] })),
        )
        .await;
        let secret = created.body["key"]
            .as_str()
            .unwrap()
            .split('.')
            .nth(1)
            .unwrap();
        let key_id = created.body["data"]["id"].as_str().unwrap();
        let hashes: Vec<String> = sqlx::query_scalar(
            "SELECT token_hash FROM auth.sessions
             UNION ALL SELECT device_hash FROM auth.sessions
             UNION ALL SELECT secret_hash FROM auth.integration_keys",
        )
        .fetch_all(&pool)
        .await
        .unwrap();

        let listed = send(
            &app,
            As::User(user.id, Some(session.session_id)),
            Method::GET,
            "/auth/sessions",
            None,
        )
        .await;
        let key_reads = [
            send(
                &app,
                As::Owner(key_owner, company_id),
                Method::GET,
                "/integration-keys",
                None,
            )
            .await,
            send(
                &app,
                As::Owner(key_owner, company_id),
                Method::GET,
                &format!("/integration-keys/{key_id}"),
                None,
            )
            .await,
            send(
                &app,
                As::Owner(key_owner, company_id),
                Method::PATCH,
                &format!("/integration-keys/{key_id}"),
                Some(json!({ "name": "ERP" })),
            )
            .await,
            send(
                &app,
                As::Owner(key_owner, company_id),
                Method::DELETE,
                &format!("/integration-keys/{key_id}"),
                None,
            )
            .await,
        ];

        let mut texts = vec![listed.body.to_string(), opened.to_string()];
        texts.extend(key_reads.iter().map(|reply| reply.body.to_string()));
        for text in texts {
            assert!(!text.contains(&token));
            assert!(!text.contains(secret));
            for hash in &hashes {
                assert!(!text.contains(hash.as_str()));
            }
            assert!(!text.contains("token"));
            assert!(!text.contains("hash"));
        }
    }

    async fn contact_change_code_sent(pool: &PgPool, user_id: Uuid, new_email: &str) -> String {
        let settings = Settings {
            code_secret: CodeSecret::new(&[7; 32]).unwrap(),
            log_codes: false,
        };
        let subscriber = crate::infra::events::subscribers(pool.clone(), settings)
            .into_iter()
            .find(|subscriber| subscriber.name() == "auth.ContactChangeRequested")
            .unwrap();
        subscriber
            .handle(&shared_kernel::events::EventEnvelope::new(
                &Caller::system(None),
                &shared_kernel::events::ContactChangeRequested {
                    user_id,
                    channel: shared_kernel::value_objects::Channel::Email,
                    destination: new_email.to_string(),
                },
            ))
            .await
            .unwrap();
        last_code(pool, new_email).await
    }

    #[sqlx::test(migrations = false)]
    async fn ac5_the_right_code_answers_200_and_ends_only_the_other_sessions(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (current, _) = logged_in(&pool, &app, "ana@example.com").await;
        let (other, _) = logged_in(&pool, &app, "+5514999999999").await;
        let current_id = authenticate_session(&pool, &current)
            .await
            .unwrap()
            .unwrap()
            .session_id;
        let code = contact_change_code_sent(&pool, user.id, "nova@example.com").await;

        let reply = send(
            &app,
            As::User(user.id, Some(current_id)),
            Method::POST,
            "/auth/contact-changes",
            Some(json!({ "email": "Nova@Example.com", "code": code })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(
            reply.body,
            json!({ "data": { "channel": "email", "destination": "nova@example.com" } })
        );
        assert!(reply.cookie.is_none());
        assert!(
            authenticate_session(&pool, &current)
                .await
                .unwrap()
                .is_some()
        );
        assert!(authenticate_session(&pool, &other).await.unwrap().is_none());
        let confirmed: Value = sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'ContactChangeConfirmed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            confirmed,
            json!({ "user_id": user.id, "channel": "email", "destination": "nova@example.com" })
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac6_a_wrong_code_answers_422_invalid_code_and_ends_no_session(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (current, _) = logged_in(&pool, &app, "ana@example.com").await;
        let (other, _) = logged_in(&pool, &app, "+5514999999999").await;
        let current_id = authenticate_session(&pool, &current)
            .await
            .unwrap()
            .unwrap()
            .session_id;
        let code = contact_change_code_sent(&pool, user.id, "nova@example.com").await;
        let wrong = if code == "000000" { "111111" } else { "000000" };

        let reply = send(
            &app,
            As::User(user.id, Some(current_id)),
            Method::POST,
            "/auth/contact-changes",
            Some(json!({ "email": "nova@example.com", "code": wrong })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["code"], "invalid_code");
        assert!(authenticate_session(&pool, &other).await.unwrap().is_some());
        let confirmed: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ContactChangeConfirmed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(confirmed, 0);
    }

    async fn contact_change_session(pool: &PgPool, app: &Router) -> (Uuid, String) {
        let (token, _) = logged_in(pool, app, "ana@example.com").await;
        let (other, _) = logged_in(pool, app, "+5514999999999").await;
        let current_id = authenticate_session(pool, &token)
            .await
            .unwrap()
            .unwrap()
            .session_id;
        (current_id, other)
    }

    async fn confirmed_events(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ContactChangeConfirmed'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn ac6_after_five_wrong_tries_even_the_right_code_answers_invalid_code(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (current_id, other) = contact_change_session(&pool, &app).await;
        let code = contact_change_code_sent(&pool, user.id, "nova@example.com").await;
        let wrong = if code == "000000" { "111111" } else { "000000" };

        for _ in 0..5 {
            let reply = send(
                &app,
                As::User(user.id, Some(current_id)),
                Method::POST,
                "/auth/contact-changes",
                Some(json!({ "email": "nova@example.com", "code": wrong })),
            )
            .await;
            assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(reply.body["error"]["code"], "invalid_code");
        }
        let right = send(
            &app,
            As::User(user.id, Some(current_id)),
            Method::POST,
            "/auth/contact-changes",
            Some(json!({ "email": "nova@example.com", "code": code })),
        )
        .await;

        assert_eq!(right.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(right.body["error"]["code"], "invalid_code");
        assert!(authenticate_session(&pool, &other).await.unwrap().is_some());
        assert_eq!(confirmed_events(&pool).await, 0);
        let attempts: i16 = sqlx::query_scalar(
            "SELECT attempts FROM auth.login_codes WHERE purpose = 'contact_change'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(attempts, 5);
    }

    #[sqlx::test(migrations = false)]
    async fn ac6_an_expired_code_answers_invalid_code_and_ends_no_session(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (current_id, other) = contact_change_session(&pool, &app).await;
        let code = contact_change_code_sent(&pool, user.id, "nova@example.com").await;
        sqlx::query(
            "UPDATE auth.login_codes
             SET created_at = created_at - interval '11 minutes',
                 expires_at = expires_at - interval '11 minutes'
             WHERE purpose = 'contact_change'",
        )
        .execute(&pool)
        .await
        .unwrap();

        let reply = send(
            &app,
            As::User(user.id, Some(current_id)),
            Method::POST,
            "/auth/contact-changes",
            Some(json!({ "email": "nova@example.com", "code": code })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["code"], "invalid_code");
        assert!(authenticate_session(&pool, &other).await.unwrap().is_some());
        assert_eq!(confirmed_events(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_confirmed_code_works_only_once(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (current_id, _) = contact_change_session(&pool, &app).await;
        let code = contact_change_code_sent(&pool, user.id, "nova@example.com").await;
        let body = || Some(json!({ "email": "nova@example.com", "code": code }));
        let first = send(
            &app,
            As::User(user.id, Some(current_id)),
            Method::POST,
            "/auth/contact-changes",
            body(),
        )
        .await;

        let again = send(
            &app,
            As::User(user.id, Some(current_id)),
            Method::POST,
            "/auth/contact-changes",
            body(),
        )
        .await;

        assert_eq!(first.status, StatusCode::OK);
        assert_eq!(again.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(again.body["error"]["code"], "invalid_code");
        assert_eq!(confirmed_events(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_code_of_another_user_does_not_confirm_my_contact_change(pool: PgPool) {
        migrate(&pool).await;
        let (user, stranger) = (
            directory_user("ana@example.com", "+5514999999999", true),
            directory_user("bruno@example.com", "+5514988888888", true),
        );
        let app = app(&pool, vec![user.clone(), stranger.clone()]);
        let code = contact_change_code_sent(&pool, stranger.id, "nova@example.com").await;

        let reply = send(
            &app,
            As::User(user.id, Some(Uuid::now_v7())),
            Method::POST,
            "/auth/contact-changes",
            Some(json!({ "email": "nova@example.com", "code": code })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["code"], "invalid_code");
        assert_eq!(confirmed_events(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn ac7_a_contact_change_code_never_opens_a_session(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let code = contact_change_code_sent(&pool, user.id, "nova@example.com").await;

        let reply = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": "ana@example.com", "code": code })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["code"], "invalid_code");
        assert!(reply.cookie.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn the_confirmation_takes_exactly_one_contact_and_the_code(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);

        for body in [
            json!({ "code": "123456" }),
            json!({ "email": "nova@example.com" }),
            json!({ "email": "nova@example.com", "phone": "(14) 97777-6666", "code": "123456" }),
            json!({ "contact": "nova@example.com", "code": "123456" }),
            json!({ "email": "nova@example.com", "code": "123456", "user_id": Uuid::now_v7() }),
        ] {
            let reply = send(
                &app,
                As::User(user.id, Some(Uuid::now_v7())),
                Method::POST,
                "/auth/contact-changes",
                Some(body.clone()),
            )
            .await;

            assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(reply.body["error"]["code"], "bad_request");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_invalid_new_contact_answers_422_on_its_field(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);

        for (body, field) in [
            (
                json!({ "email": "nova\u{0}@example.com", "code": "123456" }),
                "email",
            ),
            (json!({ "phone": "123", "code": "123456" }), "phone"),
        ] {
            let reply = send(
                &app,
                As::User(user.id, Some(Uuid::now_v7())),
                Method::POST,
                "/auth/contact-changes",
                Some(body),
            )
            .await;

            assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(reply.body["error"]["code"], "invalid");
            assert_eq!(reply.body["error"]["field"], field);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_confirmation_needs_a_user_logged_in_with_a_session(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let body = || Some(json!({ "email": "nova@example.com", "code": "123456" }));

        let anonymous = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/contact-changes",
            body(),
        )
        .await;
        let without_session = send(
            &app,
            As::User(user.id, None),
            Method::POST,
            "/auth/contact-changes",
            body(),
        )
        .await;
        let integration = send(
            &app,
            As::Integration(Uuid::now_v7(), Uuid::now_v7()),
            Method::POST,
            "/auth/contact-changes",
            body(),
        )
        .await;

        assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
        assert_eq!(without_session.status, StatusCode::UNAUTHORIZED);
        assert_eq!(integration.status, StatusCode::FORBIDDEN);
    }

    fn assert_never_cached(reply: &Reply) {
        assert_eq!(reply.headers["cache-control"], "no-store");
        assert_eq!(reply.headers["pragma"], "no-cache");
    }

    #[sqlx::test(migrations = false)]
    async fn the_answer_with_a_new_integration_key_is_never_stored_by_a_cache(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);

        let created = send(
            &app,
            As::Owner(Uuid::now_v7(), Uuid::now_v7()),
            Method::POST,
            "/integration-keys",
            Some(json!({ "name": "Balança", "permissions": ["ticket:create"] })),
        )
        .await;

        assert_eq!(created.status, StatusCode::CREATED);
        assert!(created.body["key"].is_string());
        assert_never_cached(&created);
    }

    #[sqlx::test(migrations = false)]
    async fn the_answer_that_sets_the_session_cookie_is_never_stored_by_a_cache(pool: PgPool) {
        migrate(&pool).await;
        let app = app(
            &pool,
            vec![directory_user("ana@example.com", "+5514999999999", true)],
        );
        send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ana@example.com" })),
        )
        .await;
        let code = last_code(&pool, "ana@example.com").await;

        let opened = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": "ana@example.com", "code": code })),
        )
        .await;

        assert_eq!(opened.status, StatusCode::CREATED);
        assert!(opened.cookie.is_some());
        assert_never_cached(&opened);
    }

    async fn company_purge_code_sent(
        pool: &PgPool,
        user_id: Uuid,
        destination: &str,
    ) -> (Uuid, String) {
        let settings = Settings {
            code_secret: CodeSecret::new(&[7; 32]).unwrap(),
            log_codes: false,
        };
        let subscriber = crate::infra::events::subscribers(pool.clone(), settings)
            .into_iter()
            .find(|subscriber| subscriber.name() == "auth.CompanyPurgeRequested")
            .unwrap();
        let purge_request_id = Uuid::now_v7();
        subscriber
            .handle(&shared_kernel::events::EventEnvelope::new(
                &Caller::system(None),
                &shared_kernel::events::CompanyPurgeRequested {
                    purge_request_id,
                    company_id: Uuid::now_v7(),
                    user_id,
                    channel: shared_kernel::value_objects::Channel::Email,
                    destination: destination.to_string(),
                },
            ))
            .await
            .unwrap();
        (purge_request_id, last_code(pool, destination).await)
    }

    async fn purges_confirmed(pool: &PgPool) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'CompanyPurgeConfirmed'",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    fn other_than(code: &str) -> &'static str {
        if code == "000000" { "111111" } else { "000000" }
    }

    #[sqlx::test(migrations = false)]
    async fn ac1_a_purge_request_sends_a_company_purge_code_to_the_owners_email(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);

        let (purge_request_id, _) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;

        let requested: Value = sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'LoginCodeRequested'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(requested["user_id"], json!(user.id));
        assert_eq!(requested["purpose"], "company_purge");
        assert_eq!(requested["channel"], "email");
        assert_eq!(requested["destination"], "ana@example.com");
        let bound: Uuid = sqlx::query_scalar(
            "SELECT purge_request_id FROM auth.login_codes WHERE purpose = 'company_purge'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(bound, purge_request_id);
    }

    #[sqlx::test(migrations = false)]
    async fn ac3_the_right_code_answers_200_and_publishes_company_purge_confirmed(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;

        let reply = send(
            &app,
            As::User(user.id, Some(Uuid::now_v7())),
            Method::POST,
            "/auth/company-purge-confirmations",
            Some(json!({ "purge_request_id": purge_request_id, "code": code })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(
            reply.body,
            json!({ "data": { "purge_request_id": purge_request_id } })
        );
        assert!(reply.cookie.is_none());
        assert_eq!(
            purges_confirmed(&pool).await,
            [json!({ "purge_request_id": purge_request_id, "user_id": user.id })]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac4_a_wrong_code_answers_422_invalid_code_and_confirms_nothing(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;

        let reply = send(
            &app,
            As::User(user.id, Some(Uuid::now_v7())),
            Method::POST,
            "/auth/company-purge-confirmations",
            Some(json!({ "purge_request_id": purge_request_id, "code": other_than(&code) })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.body,
            json!({ "error": {
                "code": "invalid_code",
                "message": "Código incorreto ou vencido. Confira os números ou peça um novo código."
            } })
        );
        assert!(purges_confirmed(&pool).await.is_empty());
        let attempts: i16 = sqlx::query_scalar(
            "SELECT attempts FROM auth.login_codes WHERE purpose = 'company_purge'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(attempts, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn ac4_an_expired_code_answers_422_invalid_code_and_confirms_nothing(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;
        sqlx::query(
            "UPDATE auth.login_codes
             SET created_at = created_at - interval '11 minutes',
                 expires_at = expires_at - interval '11 minutes'
             WHERE purpose = 'company_purge'",
        )
        .execute(&pool)
        .await
        .unwrap();

        let reply = send(
            &app,
            As::User(user.id, Some(Uuid::now_v7())),
            Method::POST,
            "/auth/company-purge-confirmations",
            Some(json!({ "purge_request_id": purge_request_id, "code": code })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["code"], "invalid_code");
        assert!(purges_confirmed(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn ac4_after_five_wrong_tries_even_the_right_code_answers_invalid_code(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;
        let confirm =
            |code: &str| Some(json!({ "purge_request_id": purge_request_id, "code": code }));

        for _ in 0..5 {
            let wrong = send(
                &app,
                As::User(user.id, Some(Uuid::now_v7())),
                Method::POST,
                "/auth/company-purge-confirmations",
                confirm(other_than(&code)),
            )
            .await;
            assert_eq!(wrong.body["error"]["code"], "invalid_code");
        }
        let right = send(
            &app,
            As::User(user.id, Some(Uuid::now_v7())),
            Method::POST,
            "/auth/company-purge-confirmations",
            confirm(&code),
        )
        .await;

        assert_eq!(right.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(right.body["error"]["code"], "invalid_code");
        assert!(purges_confirmed(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn ac4_a_company_purge_code_never_opens_a_session(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (_, code) = company_purge_code_sent(&pool, user.id, "ana@example.com").await;

        let reply = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": "ana@example.com", "code": code })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["code"], "invalid_code");
        assert!(reply.cookie.is_none());
        let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(sessions, 0);
        let (attempts, used_at): (i16, Option<chrono::DateTime<chrono::Utc>>) = sqlx::query_as(
            "SELECT attempts, used_at FROM auth.login_codes WHERE purpose = 'company_purge'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((attempts, used_at), (0, None));
    }

    #[sqlx::test(migrations = false)]
    async fn the_code_of_another_purge_request_answers_invalid_code(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (_, code) = company_purge_code_sent(&pool, user.id, "ana@example.com").await;

        let reply = send(
            &app,
            As::User(user.id, Some(Uuid::now_v7())),
            Method::POST,
            "/auth/company-purge-confirmations",
            Some(json!({ "purge_request_id": Uuid::now_v7(), "code": code })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["code"], "invalid_code");
        assert!(purges_confirmed(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_code_of_another_user_does_not_confirm_a_purge(pool: PgPool) {
        migrate(&pool).await;
        let (user, stranger) = (
            directory_user("ana@example.com", "+5514999999999", true),
            directory_user("bruno@example.com", "+5514988888888", true),
        );
        let app = app(&pool, vec![user.clone(), stranger.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, stranger.id, "bruno@example.com").await;

        let reply = send(
            &app,
            As::User(user.id, Some(Uuid::now_v7())),
            Method::POST,
            "/auth/company-purge-confirmations",
            Some(json!({ "purge_request_id": purge_request_id, "code": code })),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["code"], "invalid_code");
        assert!(purges_confirmed(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_purge_confirmation_needs_a_logged_in_user(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let body = || Some(json!({ "purge_request_id": Uuid::now_v7(), "code": "123456" }));

        let anonymous = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/company-purge-confirmations",
            body(),
        )
        .await;
        let integration = send(
            &app,
            As::Integration(Uuid::now_v7(), Uuid::now_v7()),
            Method::POST,
            "/auth/company-purge-confirmations",
            body(),
        )
        .await;

        assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
        assert_eq!(anonymous.body["error"]["code"], "unauthenticated");
        assert_eq!(integration.status, StatusCode::FORBIDDEN);
        assert_eq!(integration.body["error"]["code"], "forbidden");
    }

    #[sqlx::test(migrations = false)]
    async fn a_malformed_purge_confirmation_answers_400(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);

        for body in [
            json!({ "purge_request_id": "not-a-uuid", "code": "123456" }),
            json!({ "code": "123456" }),
            json!({ "purge_request_id": Uuid::now_v7() }),
            json!({ "purge_request_id": Uuid::now_v7(), "code": "123456", "user_id": Uuid::now_v7() }),
        ] {
            let reply = send(
                &app,
                As::User(Uuid::now_v7(), Some(Uuid::now_v7())),
                Method::POST,
                "/auth/company-purge-confirmations",
                Some(body.clone()),
            )
            .await;

            assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(reply.body["error"]["code"], "bad_request");
        }
    }

    fn purge_requested(
        purge_request_id: Uuid,
        user_id: Uuid,
        channel: shared_kernel::value_objects::Channel,
        destination: &str,
    ) -> shared_kernel::events::EventEnvelope {
        shared_kernel::events::EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::CompanyPurgeRequested {
                purge_request_id,
                company_id: Uuid::now_v7(),
                user_id,
                channel,
                destination: destination.to_string(),
            },
        )
    }

    async fn deliver(pool: &PgPool, name: &str, envelope: &shared_kernel::events::EventEnvelope) {
        let settings = Settings {
            code_secret: CodeSecret::new(&[7; 32]).unwrap(),
            log_codes: false,
        };
        crate::infra::events::subscribers(pool.clone(), settings)
            .into_iter()
            .find(|subscriber| subscriber.name() == name)
            .unwrap()
            .handle(envelope)
            .await
            .unwrap();
    }

    async fn confirm_purge(
        app: &Router,
        user_id: Uuid,
        purge_request_id: Uuid,
        code: &str,
    ) -> Reply {
        send(
            app,
            As::User(user_id, Some(Uuid::now_v7())),
            Method::POST,
            "/auth/company-purge-confirmations",
            Some(json!({ "purge_request_id": purge_request_id, "code": code })),
        )
        .await
    }

    async fn confirm_purge_in_parallel(
        app: &Router,
        user_id: Uuid,
        purge_request_id: Uuid,
        codes: &[&str],
    ) -> Vec<Reply> {
        let tasks: Vec<_> = codes
            .iter()
            .map(|code| {
                let (app, code) = (app.clone(), code.to_string());
                tokio::spawn(
                    async move { confirm_purge(&app, user_id, purge_request_id, &code).await },
                )
            })
            .collect();
        let mut replies = Vec::new();
        for task in tasks {
            replies.push(task.await.unwrap());
        }
        replies
    }

    async fn purge_code_row(pool: &PgPool) -> (i16, Option<chrono::DateTime<chrono::Utc>>) {
        sqlx::query_as(
            "SELECT attempts, used_at FROM auth.login_codes WHERE purpose = 'company_purge'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn action_payloads(pool: &PgPool, action: &str) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = $1
             ORDER BY created_at, id",
        )
        .bind(action)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_confirmations_with_the_right_code_answer_200_once_and_publish_once(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;

        let replies = confirm_purge_in_parallel(
            &app,
            user.id,
            purge_request_id,
            &[&code, &code, &code, &code],
        )
        .await;

        let confirmed = replies
            .iter()
            .filter(|reply| reply.status == StatusCode::OK)
            .count();
        let refused: Vec<_> = replies
            .iter()
            .filter(|reply| reply.status != StatusCode::OK)
            .collect();
        assert_eq!(confirmed, 1);
        for reply in refused {
            assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(reply.body["error"]["code"], "invalid_code");
        }
        assert_eq!(
            purges_confirmed(&pool).await,
            [json!({ "purge_request_id": purge_request_id, "user_id": user.id })]
        );
        assert_eq!(
            action_payloads(&pool, "auth.login_code.confirm_company_purge")
                .await
                .len(),
            1
        );
        assert!(purge_code_row(&pool).await.1.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_wrong_tries_count_five_at_most_and_the_right_code_then_fails(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;
        let wrong = other_than(&code);

        let replies = confirm_purge_in_parallel(
            &app,
            user.id,
            purge_request_id,
            &[wrong, wrong, wrong, wrong, wrong, wrong, wrong, wrong],
        )
        .await;
        let after = confirm_purge(&app, user.id, purge_request_id, &code).await;

        for reply in replies.iter().chain([&after]) {
            assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(reply.body["error"]["code"], "invalid_code");
        }
        assert_eq!(purge_code_row(&pool).await, (5, None));
        assert_eq!(
            action_payloads(&pool, "auth.login_code.attempt")
                .await
                .len(),
            5
        );
        assert!(purges_confirmed(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_login_code_never_confirms_a_company_purge(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, purge_code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;
        send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "+5514999999999" })),
        )
        .await;
        let login_code = last_code(&pool, "+5514999999999").await;

        let with_login_code = confirm_purge(&app, user.id, purge_request_id, &login_code).await;
        let with_login_code_and_unknown_request =
            confirm_purge(&app, user.id, Uuid::now_v7(), &login_code).await;

        assert_ne!(login_code, purge_code);
        for reply in [&with_login_code, &with_login_code_and_unknown_request] {
            assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(reply.body["error"]["code"], "invalid_code");
        }
        assert!(purges_confirmed(&pool).await.is_empty());
        let (login_attempts, login_used): (i16, Option<chrono::DateTime<chrono::Utc>>) =
            sqlx::query_as(
                "SELECT attempts, used_at FROM auth.login_codes WHERE purpose = 'login'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((login_attempts, login_used), (0, None));
        assert_eq!(purge_code_row(&pool).await, (1, None));
        let right = confirm_purge(&app, user.id, purge_request_id, &purge_code).await;
        assert_eq!(right.status, StatusCode::OK, "{}", right.body);
    }

    #[sqlx::test(migrations = false)]
    async fn the_code_works_once_and_a_second_confirmation_publishes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;

        let first = confirm_purge(&app, user.id, purge_request_id, &code).await;
        let again = confirm_purge(&app, user.id, purge_request_id, &code).await;

        assert_eq!(first.status, StatusCode::OK);
        assert_eq!(again.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(again.body["error"]["code"], "invalid_code");
        assert_eq!(purges_confirmed(&pool).await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn neither_the_code_nor_its_hash_reaches_an_audit_record_or_an_event_but_the_request(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;
        let wrong = other_than(&code);
        confirm_purge(&app, user.id, purge_request_id, wrong).await;
        let confirmed = confirm_purge(&app, user.id, purge_request_id, &code).await;
        assert_eq!(confirmed.status, StatusCode::OK);
        let hash: String = sqlx::query_scalar("SELECT code_hash FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();

        let others: Vec<Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type <> 'LoginCodeRequested'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();

        assert!(others.len() >= 4);
        for payload in others {
            let text = payload.to_string();
            assert!(!text.contains(&format!("\"{code}\"")), "{text}");
            assert!(!text.contains(&format!("\"{wrong}\"")), "{text}");
            assert!(!text.contains(&hash), "{text}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_request_delivered_twice_sends_one_code_and_one_event(pool: PgPool) {
        migrate(&pool).await;
        let user_id = Uuid::now_v7();
        let envelope = purge_requested(
            Uuid::now_v7(),
            user_id,
            shared_kernel::value_objects::Channel::Email,
            "ana@example.com",
        );

        deliver(&pool, "auth.CompanyPurgeRequested", &envelope).await;
        deliver(&pool, "auth.CompanyPurgeRequested", &envelope).await;

        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();
        let sent: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'LoginCodeRequested'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let inbox: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.inbox WHERE subscriber = 'auth.CompanyPurgeRequested'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((codes, sent, inbox), (1, 1, 1));
    }

    #[sqlx::test(migrations = false)]
    async fn a_second_request_to_the_same_destination_within_a_minute_sends_nothing_but_is_remembered(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let user_id = Uuid::now_v7();
        let first = purge_requested(
            Uuid::now_v7(),
            user_id,
            shared_kernel::value_objects::Channel::Email,
            "ana@example.com",
        );
        let second = purge_requested(
            Uuid::now_v7(),
            user_id,
            shared_kernel::value_objects::Channel::Email,
            "ana@example.com",
        );

        deliver(&pool, "auth.CompanyPurgeRequested", &first).await;
        deliver(&pool, "auth.CompanyPurgeRequested", &second).await;
        deliver(&pool, "auth.CompanyPurgeRequested", &second).await;

        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();
        let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((codes, inbox), (1, 2));
        assert_eq!(
            action_payloads(&pool, "auth.login_code.send_company_purge_code")
                .await
                .len(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_request_asked_last_decides_which_code_confirms_even_when_handled_first(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let purge_request_id = Uuid::now_v7();
        let mut asked_first = purge_requested(
            purge_request_id,
            user.id,
            shared_kernel::value_objects::Channel::Email,
            "ana@example.com",
        );
        let mut asked_last = purge_requested(
            purge_request_id,
            user.id,
            shared_kernel::value_objects::Channel::WhatsApp,
            "+5514999999999",
        );
        asked_first.occurred_at = chrono::Utc::now() - chrono::TimeDelta::seconds(8);
        asked_last.occurred_at = chrono::Utc::now() - chrono::TimeDelta::seconds(4);

        deliver(&pool, "auth.CompanyPurgeRequested", &asked_last).await;
        deliver(&pool, "auth.CompanyPurgeRequested", &asked_first).await;
        let email_code = last_code(&pool, "ana@example.com").await;
        let phone_code = last_code(&pool, "+5514999999999").await;

        let replaced = confirm_purge(&app, user.id, purge_request_id, &email_code).await;
        let newest = confirm_purge(&app, user.id, purge_request_id, &phone_code).await;

        assert_ne!(email_code, phone_code);
        assert_eq!(replaced.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(replaced.body["error"]["code"], "invalid_code");
        assert_eq!(newest.status, StatusCode::OK, "{}", newest.body);
        assert_eq!(purges_confirmed(&pool).await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_purged_event_deletes_every_key_of_that_company_and_no_other(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool, vec![]);
        let (user_id, company_id, other_company_id) =
            (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let mut keys = Vec::new();
        for (company, name) in [
            (company_id, "Automação da balança"),
            (company_id, "ERP do escritório"),
            (other_company_id, "Automação da balança"),
        ] {
            let created = send(
                &app,
                As::Owner(user_id, company),
                Method::POST,
                "/integration-keys",
                Some(json!({ "name": name, "permissions": ["ticket:create"] })),
            )
            .await;
            assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
            keys.push((
                created.body["key"].as_str().unwrap().to_string(),
                created.body["data"]["id"].as_str().unwrap().to_string(),
            ));
        }
        let revoked = send(
            &app,
            As::Owner(user_id, company_id),
            Method::DELETE,
            &format!("/integration-keys/{}", keys[1].1),
            None,
        )
        .await;
        assert_eq!(revoked.status, StatusCode::OK);
        let purged = shared_kernel::events::EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::CompanyPurged { company_id },
        );

        deliver(&pool, "auth.CompanyPurged", &purged).await;
        deliver(&pool, "auth.CompanyPurged", &purged).await;

        let left: Vec<(Uuid,)> = sqlx::query_as("SELECT company_id FROM auth.integration_keys")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(left, [(other_company_id,)]);
        assert_eq!(authenticate_key(&pool, &keys[0].0).await.unwrap(), None);
        assert_eq!(authenticate_key(&pool, &keys[1].0).await.unwrap(), None);
        assert!(authenticate_key(&pool, &keys[2].0).await.unwrap().is_some());
        let actions = action_payloads(&pool, "auth.company_purged").await;
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action["entity"], "company");
        assert_eq!(action["entity_id"], json!(company_id));
        assert_eq!(action["company_id"], json!(company_id));
        assert_eq!(action["before"], Value::Null);
        assert_eq!(action["after"], json!({ "integration_keys": 2 }));
        let text = action.to_string();
        assert!(!text.contains("balança"));
        for (key, _) in &keys {
            assert!(!text.contains(key.split('.').nth(1).unwrap()));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_purged_event_for_a_company_without_keys_records_only_the_inbox(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let purged = shared_kernel::events::EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::CompanyPurged {
                company_id: Uuid::now_v7(),
            },
        );

        deliver(&pool, "auth.CompanyPurged", &purged).await;
        deliver(&pool, "auth.CompanyPurged", &purged).await;

        assert!(
            action_payloads(&pool, "auth.company_purged")
                .await
                .is_empty()
        );
        let inbox: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.inbox WHERE subscriber = 'auth.CompanyPurged'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(inbox, 1);
    }

    async fn plant_failed_tries(pool: &PgPool, user_id: Uuid, count: i32, minutes_ago: i32) {
        for index in 0..count {
            sqlx::query(
                "INSERT INTO auth.login_code_attempts (id, user_id, login_code_id, attempted_at)
                 VALUES ($1, $2, $3, now() - make_interval(mins => $4))",
            )
            .bind(Uuid::now_v7())
            .bind(user_id)
            .bind(Uuid::now_v7())
            .bind(minutes_ago + index)
            .execute(pool)
            .await
            .unwrap();
        }
    }

    async fn plant_sent_codes(pool: &PgPool, user_id: Uuid, count: i32) {
        for index in 1..=count {
            sqlx::query(
                "INSERT INTO auth.login_codes
                   (id, user_id, purpose, channel, destination, code_hash, expires_at, created_at)
                 VALUES ($1, $2, 'login', 'email', $3, 'h',
                         now() - make_interval(hours => $4) + interval '10 minutes',
                         now() - make_interval(hours => $4))",
            )
            .bind(Uuid::now_v7())
            .bind(user_id)
            .bind(format!("planted-{index}@example.com"))
            .bind(index)
            .execute(pool)
            .await
            .unwrap();
        }
    }

    async fn plant_login_code(pool: &PgPool, user_id: Uuid, destination: &str, code: &str) {
        let code = crate::enterprise::value_objects::login_code::code::Code::parse(code).unwrap();
        let hash = CodeSecret::new(&[7; 32]).unwrap().hash(&code);
        sqlx::query(
            "INSERT INTO auth.login_codes
               (id, user_id, purpose, channel, destination, code_hash, expires_at, created_at)
             VALUES ($1, $2, 'login', 'email', $3, $4, now() + interval '10 minutes', now())",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(destination)
        .bind(hash)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn failed_tries_of(pool: &PgPool, user_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.login_code_attempts WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn sessions_of(pool: &PgPool, user_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.sessions WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn codes_of(pool: &PgPool, user_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.login_codes WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn requested_events(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'LoginCodeRequested'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn login(app: &Router, contact: &str, code: &str) -> Reply {
        send(
            app,
            As::Anonymous,
            Method::POST,
            "/auth/sessions",
            Some(json!({ "contact": contact, "code": code })),
        )
        .await
    }

    async fn confirm_contact(app: &Router, user_id: Uuid, email: &str, code: &str) -> Reply {
        send(
            app,
            As::User(user_id, Some(Uuid::now_v7())),
            Method::POST,
            "/auth/contact-changes",
            Some(json!({ "email": email, "code": code })),
        )
        .await
    }

    fn invalid_code_body() -> Value {
        json!({ "error": {
            "code": "invalid_code",
            "message": "Código incorreto ou vencido. Confira os números ou peça um novo código."
        } })
    }

    fn too_many_attempts_body() -> Value {
        json!({ "error": {
            "code": "too_many_attempts",
            "message": "Muitas tentativas. Tente de novo mais tarde."
        } })
    }

    #[sqlx::test(migrations = false)]
    async fn a_capped_login_is_indistinguishable_from_a_wrong_code_and_from_an_unknown_contact(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let capped = directory_user("ana@example.com", "+5514999999999", true);
        let other = directory_user("bia@example.com", "+5514988888888", true);
        let app = app(&pool, vec![capped.clone(), other.clone()]);
        plant_login_code(&pool, capped.id, "ana@example.com", "123456").await;
        plant_login_code(&pool, other.id, "bia@example.com", "123456").await;
        plant_failed_tries(&pool, capped.id, 20, 5).await;

        let by_email = login(&app, "ana@example.com", "123456").await;
        let by_phone = login(&app, "(14) 99999-9999", "123456").await;
        let wrong = login(&app, "bia@example.com", "000000").await;
        let unknown = login(&app, "ninguem@example.com", "123456").await;

        for reply in [&by_email, &by_phone, &wrong, &unknown] {
            assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(reply.body, invalid_code_body());
            assert!(reply.cookie.is_none());
            assert_eq!(reply.headers, wrong.headers);
        }
        assert_eq!(sessions_of(&pool, capped.id).await, 0);
        assert_eq!(failed_tries_of(&pool, capped.id).await, 20);
        let attempts: i16 =
            sqlx::query_scalar("SELECT attempts FROM auth.login_codes WHERE user_id = $1")
                .bind(capped.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(attempts, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn twenty_wrong_tries_over_every_flow_cap_the_user_until_the_oldest_ages_out(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (first_request, _) = company_purge_code_sent(&pool, user.id, "p1@example.com").await;
        let (second_request, _) = company_purge_code_sent(&pool, user.id, "p2@example.com").await;
        let (third_request, purge_code) =
            company_purge_code_sent(&pool, user.id, "p3@example.com").await;
        contact_change_code_sent(&pool, user.id, "nova@example.com").await;
        plant_login_code(&pool, user.id, "ana@example.com", "123456").await;

        for _ in 0..5 {
            assert_eq!(
                login(&app, "ana@example.com", "000000").await.body,
                invalid_code_body()
            );
            assert_eq!(
                confirm_contact(&app, user.id, "nova@example.com", "000000")
                    .await
                    .body,
                invalid_code_body()
            );
            assert_eq!(
                confirm_purge(&app, user.id, first_request, "000000")
                    .await
                    .body,
                invalid_code_body()
            );
            assert_eq!(
                confirm_purge(&app, user.id, second_request, "000000")
                    .await
                    .body,
                invalid_code_body()
            );
        }
        assert_eq!(failed_tries_of(&pool, user.id).await, 20);
        plant_login_code(&pool, user.id, "ana@example.com", "123456").await;

        let purge = confirm_purge(&app, user.id, third_request, &purge_code).await;
        let contact = confirm_contact(&app, user.id, "nova@example.com", "123456").await;
        let fresh_login = login(&app, "ana@example.com", "123456").await;

        assert_eq!(purge.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(purge.body, too_many_attempts_body());
        assert_eq!(contact.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(contact.body, too_many_attempts_body());
        assert_eq!(fresh_login.body, invalid_code_body());
        assert!(fresh_login.cookie.is_none());
        assert!(purges_confirmed(&pool).await.is_empty());
        assert_eq!(confirmed_events(&pool).await, 0);
        assert_eq!(sessions_of(&pool, user.id).await, 0);
        assert_eq!(failed_tries_of(&pool, user.id).await, 20);

        sqlx::query(
            "UPDATE auth.login_code_attempts SET attempted_at = now() - interval '24 hours 1 minute'
             WHERE id = (SELECT id FROM auth.login_code_attempts ORDER BY attempted_at LIMIT 1)",
        )
        .execute(&pool)
        .await
        .unwrap();

        let opened = login(&app, "ana@example.com", "123456").await;
        let confirmed_purge = confirm_purge(&app, user.id, third_request, &purge_code).await;
        let contact_code = contact_change_code_sent(&pool, user.id, "outro@example.com").await;
        let confirmed_contact =
            confirm_contact(&app, user.id, "outro@example.com", &contact_code).await;

        assert_eq!(opened.status, StatusCode::CREATED, "{}", opened.body);
        assert_eq!(
            confirmed_purge.status,
            StatusCode::OK,
            "{}",
            confirmed_purge.body
        );
        assert_eq!(
            confirmed_contact.status,
            StatusCode::OK,
            "{}",
            confirmed_contact.body
        );
        assert_eq!(failed_tries_of(&pool, user.id).await, 20);
        let in_the_window: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.login_code_attempts
             WHERE user_id = $1 AND attempted_at > now() - interval '24 hours'",
        )
        .bind(user.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(in_the_window, 19);
    }

    #[sqlx::test(migrations = false)]
    async fn the_tries_of_one_user_never_lock_another_user_out(pool: PgPool) {
        migrate(&pool).await;
        let capped = directory_user("ana@example.com", "+5514999999999", true);
        let other = directory_user("bia@example.com", "+5514988888888", true);
        let app = app(&pool, vec![capped.clone(), other.clone()]);
        plant_failed_tries(&pool, capped.id, 20, 5).await;
        plant_login_code(&pool, other.id, "bia@example.com", "123456").await;

        let reply = login(&app, "bia@example.com", "123456").await;

        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        assert_eq!(failed_tries_of(&pool, other.id).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_user_at_the_send_cap_gets_the_uniform_202_and_no_code(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        plant_sent_codes(&pool, user.id, 20).await;

        let capped = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ana@example.com" })),
        )
        .await;
        let by_phone = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "(14) 99999-9999" })),
        )
        .await;
        let unknown = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ninguem@example.com" })),
        )
        .await;

        for reply in [&capped, &by_phone, &unknown] {
            assert_eq!(reply.status, StatusCode::ACCEPTED);
            assert_eq!(reply.body, json!({ "data": { "status": "accepted" } }));
            assert_eq!(reply.headers, unknown.headers);
        }
        assert_eq!(codes_of(&pool, user.id).await, 20);
        assert_eq!(requested_events(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_user_at_the_failed_try_cap_gets_the_uniform_202_and_no_code(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        plant_failed_tries(&pool, user.id, 20, 5).await;

        let capped = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ana@example.com" })),
        )
        .await;
        let unknown = send(
            &app,
            As::Anonymous,
            Method::POST,
            "/auth/codes",
            Some(json!({ "contact": "ninguem@example.com" })),
        )
        .await;

        for reply in [&capped, &unknown] {
            assert_eq!(reply.status, StatusCode::ACCEPTED);
            assert_eq!(reply.body, json!({ "data": { "status": "accepted" } }));
            assert_eq!(reply.headers, unknown.headers);
        }
        assert_eq!(codes_of(&pool, user.id).await, 0);
        assert_eq!(requested_events(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_capped_user_is_refused_the_right_contact_change_code_sent_before_the_cap(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let code = contact_change_code_sent(&pool, user.id, "nova@example.com").await;
        plant_failed_tries(&pool, user.id, 20, 5).await;

        let reply = confirm_contact(&app, user.id, "nova@example.com", &code).await;

        assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(reply.body, too_many_attempts_body());
        assert_eq!(confirmed_events(&pool).await, 0);
        let (attempts, used_at): (i16, Option<chrono::DateTime<chrono::Utc>>) = sqlx::query_as(
            "SELECT attempts, used_at FROM auth.login_codes WHERE purpose = 'contact_change'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((attempts, used_at), (0, None));
        assert_eq!(failed_tries_of(&pool, user.id).await, 20);
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_right_logins_open_one_session_and_leave_no_try(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        plant_login_code(&pool, user.id, "ana@example.com", "123456").await;
        let tasks: Vec<_> = (0..4)
            .map(|_| {
                let app = app.clone();
                tokio::spawn(async move { login(&app, "ana@example.com", "123456").await })
            })
            .collect();
        let mut replies = Vec::new();
        for task in tasks {
            replies.push(task.await.unwrap());
        }

        let opened = replies
            .iter()
            .filter(|reply| reply.status == StatusCode::CREATED)
            .count();
        assert_eq!(opened, 1);
        for reply in replies
            .iter()
            .filter(|reply| reply.status != StatusCode::CREATED)
        {
            assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(reply.body, invalid_code_body());
            assert!(reply.cookie.is_none());
        }
        assert_eq!(sessions_of(&pool, user.id).await, 1);
        assert_eq!(failed_tries_of(&pool, user.id).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_right_purge_confirmations_leave_no_try(pool: PgPool) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        let (purge_request_id, code) =
            company_purge_code_sent(&pool, user.id, "ana@example.com").await;

        confirm_purge_in_parallel(
            &app,
            user.id,
            purge_request_id,
            &[&code, &code, &code, &code],
        )
        .await;

        assert_eq!(purges_confirmed(&pool).await.len(), 1);
        assert_eq!(failed_tries_of(&pool, user.id).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_send_cap_stops_the_21st_code_of_any_flow_but_not_a_code_sent_before_it(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let user = directory_user("ana@example.com", "+5514999999999", true);
        let app = app(&pool, vec![user.clone()]);
        plant_sent_codes(&pool, user.id, 19).await;
        let last_allowed = contact_change_code_sent(&pool, user.id, "nova@example.com").await;
        let refused = shared_kernel::events::EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::ContactChangeRequested {
                user_id: user.id,
                channel: shared_kernel::value_objects::Channel::Email,
                destination: "outra@example.com".to_string(),
            },
        );
        let purge_refused = purge_requested(
            Uuid::now_v7(),
            user.id,
            shared_kernel::value_objects::Channel::Email,
            "p1@example.com",
        );

        deliver(&pool, "auth.ContactChangeRequested", &refused).await;
        deliver(&pool, "auth.ContactChangeRequested", &refused).await;
        deliver(&pool, "auth.CompanyPurgeRequested", &purge_refused).await;
        let not_sent = confirm_contact(&app, user.id, "outra@example.com", "123456").await;
        let sent_before = confirm_contact(&app, user.id, "nova@example.com", &last_allowed).await;

        assert_eq!(codes_of(&pool, user.id).await, 20);
        assert_eq!(requested_events(&pool).await, 1);
        let inbox: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.inbox
             WHERE subscriber IN ('auth.ContactChangeRequested', 'auth.CompanyPurgeRequested')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(inbox, 3);
        assert_eq!(not_sent.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(not_sent.body, too_many_attempts_body());
        assert_eq!(sent_before.status, StatusCode::OK, "{}", sent_before.body);
    }

    async fn plant_tries(pool: &PgPool, tries: Vec<LoginActivity>) {
        let activity = PgLoginActivityRepository::new(pool.clone());
        for tried in tries {
            activity.record_try(&tried).await.unwrap();
        }
    }

    #[sqlx::test(migrations = false)]
    async fn with_the_protection_on_every_route_counts_by_the_browser_or_by_the_address(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let ana = directory_user("ana@example.com", "+5514999999999", true);
        let app = protected_app(&pool, vec![ana.clone()]);
        let known = device_of(&login_from(&pool, &app, &ana, "theme=dark").await);
        let change_code = contact_change_code_sent(&pool, ana.id, "nova@example.com").await;
        let (purge_request_id, purge_code) =
            company_purge_code_sent(&pool, ana.id, "dona@example.com").await;

        for cookies in ["theme=dark".to_string(), format!("device={known}")] {
            for (uri, body, status) in [
                (
                    "/auth/codes",
                    json!({ "contact": "ana@example.com" }),
                    StatusCode::ACCEPTED,
                ),
                (
                    "/auth/sessions",
                    json!({ "contact": "ana@example.com", "code": "000000" }),
                    StatusCode::UNPROCESSABLE_ENTITY,
                ),
                (
                    "/auth/contact-changes",
                    json!({ "email": "nova@example.com", "code": other_than(&change_code) }),
                    StatusCode::UNPROCESSABLE_ENTITY,
                ),
                (
                    "/auth/company-purge-confirmations",
                    json!({
                        "purge_request_id": purge_request_id,
                        "code": other_than(&purge_code)
                    }),
                    StatusCode::UNPROCESSABLE_ENTITY,
                ),
            ] {
                let who = As::User(ana.id, Some(Uuid::now_v7()));
                let reply =
                    send_with_cookies(&app, &cookies, who, Method::POST, uri, Some(body)).await;
                assert_eq!(reply.status, status, "{uri}: {}", reply.body);
            }
        }

        let counted: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT kind, count(*), count(DISTINCT source_key) FROM auth.login_activity
             GROUP BY kind ORDER BY kind",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            counted,
            [
                ("code_request".to_string(), 2, 2),
                ("confirmation_try".to_string(), 4, 2),
                ("login_try".to_string(), 2, 2),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn with_the_protection_on_twenty_wrong_tries_and_twenty_codes_stop_no_login(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let ana = directory_user("ana@example.com", "+5514999999999", true);
        let app = protected_app(&pool, vec![ana.clone()]);
        plant_failed_tries(&pool, ana.id, 20, 5).await;
        plant_sent_codes(&pool, ana.id, 20).await;

        logged_in(&pool, &app, "ana@example.com").await;

        assert_eq!(sessions_of(&pool, ana.id).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_confirmation_from_a_locked_address_answers_429(pool: PgPool) {
        migrate(&pool).await;
        let ana = directory_user("ana@example.com", "+5514999999999", true);
        let app = protected_app(&pool, vec![ana.clone()]);
        let code = contact_change_code_sent(&pool, ana.id, "nova@example.com").await;
        let (purge_request_id, purge_code) =
            company_purge_code_sent(&pool, ana.id, "ana@example.com").await;
        plant_tries(&pool, tries_from(OFFICE, 30)).await;

        let change = confirm_contact(&app, ana.id, "nova@example.com", &code).await;
        let purge = confirm_purge(&app, ana.id, purge_request_id, &purge_code).await;

        for reply in [change, purge] {
            assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
            assert_eq!(reply.body, too_many_attempts_body());
        }
        assert_eq!(failed_tries_of(&pool, ana.id).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn while_a_refusal_waits_the_only_connection_opens_the_session_of_someone_else(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let ana = directory_user("ana@example.com", "+5514999999999", true);
        let bia = directory_user("bia@example.com", "+5514988888888", true);
        plant_login_code(&pool, ana.id, "ana@example.com", "123456").await;
        plant_login_code(&pool, bia.id, "bia@example.com", "123456").await;
        plant_tries(&pool, tries_on("ana@example.com", 9)).await;
        let one = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with((*pool.connect_options()).clone())
            .await
            .unwrap();
        let app = protected_app(&one, vec![ana.clone(), bia]);
        let waiting = app.clone();
        let refusal =
            tokio::spawn(async move { login(&waiting, "ana@example.com", "000000").await });
        let limit = Duration::from_secs(5);
        let counted = async {
            while failed_tries_of(&pool, ana.id).await == 0 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(limit, counted).await.unwrap();

        let opened = tokio::time::timeout(limit, login(&app, "bia@example.com", "123456")).await;

        assert_eq!(opened.unwrap().status, StatusCode::CREATED);
        assert!(!refusal.is_finished());
        refusal.abort();
    }

    #[test]
    fn documents_every_answer_of_the_purge_confirmation() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let operation = &spec["paths"]["/auth/company-purge-confirmations"]["post"];

        assert_eq!(
            operation["operationId"],
            "auth_login_code_confirm_company_purge"
        );
        for status in ["200", "400", "401", "403", "422", "429", "500"] {
            assert!(operation["responses"].get(status).is_some(), "{status}");
        }
    }

    #[test]
    fn documents_that_the_answers_with_a_secret_are_never_cached() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();

        for (path, status) in [("/integration-keys", "201"), ("/auth/sessions", "201")] {
            let headers = &spec["paths"][path]["post"]["responses"][status]["headers"];
            assert!(headers.get("Cache-Control").is_some(), "{path}");
            assert!(headers.get("Pragma").is_some(), "{path}");
        }
    }

    #[test]
    fn documents_the_active_company_header_only_on_the_key_routes() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let header = json!({ "$ref": "#/components/parameters/XCompanyId" });

        for path in COMPANY_PATHS {
            for operation in spec["paths"][path].as_object().unwrap().values() {
                assert_eq!(operation["parameters"][0], header, "{path}");
            }
        }
        for path in [
            "/auth/codes",
            "/auth/sessions",
            "/auth/sessions/current",
            "/auth/company-purge-confirmations",
        ] {
            for operation in spec["paths"][path].as_object().unwrap().values() {
                let parameters = operation["parameters"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                assert!(!parameters.contains(&header), "{path}");
            }
        }
    }
}
