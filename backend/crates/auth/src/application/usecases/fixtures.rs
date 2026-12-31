use std::collections::BTreeSet;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::value_objects::{Channel, Email, LoginCodePurpose, Permission, Phone};
use shared_kernel::{Actor, Caller, CallerKind, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::client_metadata::ClientMetadata;
use crate::application::ports::assistant_companies::AssistantCompany;
use crate::application::ports::fakes::user_directory::FakeUserDirectory;
use crate::application::ports::user_directory::{DirectoryUser, UserDirectory};
use crate::application::repositories::fakes::login_activity_repository::FakeLoginActivityRepository;
use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
use crate::application::usecases::assistant::AssistantPolicy;
use crate::application::usecases::lockout_protection::LockoutProtection;
use crate::enterprise::entities::assistant_authorization::{
    AssistantAuthorization, AuthorizationParams, GrantCompany,
};
use crate::enterprise::entities::assistant_connection::{
    AssistantConnection, AssistantToken, ConnectionCompany, TokenKind,
};
use crate::enterprise::entities::integration_key::IntegrationKey;
use crate::enterprise::entities::login_activity::{LoginActivity, Source};
use crate::enterprise::entities::login_code::{LoginCode, LoginCodeRecord};
use crate::enterprise::value_objects::assistant_scope::AssistantScope;
use crate::enterprise::value_objects::contact::Contact;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
use crate::enterprise::value_objects::redirect_allow_list::RedirectAllowList;
use crate::enterprise::value_objects::secret::{Secret, SecretHash};

pub const CATALOG: &[&str] = &[
    "integration_key:create",
    "integration_key:read",
    "integration_key:update",
    "integration_key:delete",
    "partner:create",
    "partner:read",
    "partner_payment_account:create",
    "partner_payment_account:read",
    "partner_payment_account:update",
    "partner_payment_account:delete",
    "ticket:create",
    "ticket:read",
];

pub fn catalog() -> Arc<[&'static str]> {
    CATALOG.into()
}

pub fn permissions(values: &[&str]) -> BTreeSet<Permission> {
    values
        .iter()
        .map(|value| Permission::new(value, CATALOG).unwrap())
        .collect()
}

pub fn code_secret() -> CodeSecret {
    CodeSecret::new(&[7; 32]).unwrap()
}

pub fn login_try(user_id: Uuid, at: DateTime<Utc>) -> LoginActivity {
    let contact = Contact::parse("ana@example.com").unwrap();
    LoginActivity::login_try(&code_secret(), &contact, Some(user_id), None, at)
}

/// The address that the requests of the tests come from.
pub const OFFICE: &str = "203.0.113.7";

/// The lock-out protection turned on.
pub fn lockout_protection(
    login_activity: &Arc<FakeLoginActivityRepository>,
    sessions: &Arc<FakeSessionRepository>,
) -> Option<Arc<LockoutProtection>> {
    Some(Arc::new(LockoutProtection::new(
        login_activity.clone(),
        sessions.clone(),
        code_secret(),
    )))
}

/// Tries sent from one address, each for another contact.
pub fn tries_from(ip: &str, count: usize) -> Vec<LoginActivity> {
    let source = Source::address(ip.parse().unwrap());
    (0..count)
        .map(|number| {
            let contact = Contact::parse(&format!("pessoa{number}@example.com")).unwrap();
            let now = shared_kernel::now();
            LoginActivity::login_try(&code_secret(), &contact, None, source.as_ref(), now)
        })
        .collect()
}

/// Tries that strangers sent for one contact.
pub fn tries_on(contact: &str, count: usize) -> Vec<LoginActivity> {
    let contact = Contact::parse(contact).unwrap();
    (0..count)
        .map(|_| {
            let now = shared_kernel::now();
            LoginActivity::login_try(&code_secret(), &contact, None, None, now)
        })
        .collect()
}

pub fn confirmations_of(user_id: Uuid, count: usize) -> Vec<LoginActivity> {
    (0..count)
        .map(|_| {
            LoginActivity::confirmation_try(&code_secret(), user_id, None, shared_kernel::now())
        })
        .collect()
}

pub fn sent_hours_ago(user_id: Uuid, hours: i64) -> LoginCode {
    code_sent_hours_ago(user_id, LoginCodePurpose::Login, hours)
}

pub fn code_sent_hours_ago(user_id: Uuid, purpose: LoginCodePurpose, hours: i64) -> LoginCode {
    let created_at = shared_kernel::now() - TimeDelta::hours(hours);
    LoginCode::restore(LoginCodeRecord {
        id: Uuid::now_v7(),
        user_id,
        purpose,
        purge_request_id: None,
        channel: Channel::Email,
        destination: format!("{}@example.com", Uuid::now_v7()),
        code_hash: "hash".to_string(),
        attempts: 0,
        expires_at: created_at + TimeDelta::minutes(10),
        used_at: None,
        created_at,
    })
    .unwrap()
}

pub fn codes_sent_by_email(purpose: LoginCodePurpose, count: usize) -> Vec<LoginCode> {
    (0..count)
        .map(|number| {
            LoginCode::new(
                Uuid::now_v7(),
                purpose,
                None,
                Channel::Email,
                &format!("p{number}@example.com"),
                "hash".to_string(),
            )
            .unwrap()
        })
        .collect()
}

pub fn secret(byte: u8) -> Secret {
    Secret::generate(|bytes| {
        bytes.fill(byte);
        Ok::<_, Infallible>(())
    })
    .unwrap()
}

pub fn directory_user(email: &str, phone: &str, confirmed: bool) -> DirectoryUser {
    DirectoryUser {
        id: Uuid::now_v7(),
        email: Some(Email::new(email).unwrap()),
        email_proven: confirmed,
        phone: Phone::new(phone).unwrap(),
        phone_proven: confirmed,
        confirmed,
        confirmation_channel: Some(Channel::Email),
    }
}

pub fn ana() -> DirectoryUser {
    directory_user("ana@example.com", "+5514999999999", true)
}

pub fn anonymous() -> Caller {
    Caller::new(Some(Uuid::now_v7()), CallerKind::Anonymous)
}

pub fn user_caller(user_id: Uuid) -> Caller {
    Caller::new(Some(Uuid::now_v7()), CallerKind::User(user_id))
}

pub fn owner(company_id: Uuid) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        true,
        BTreeSet::new(),
    )
}

pub fn restricted(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        false,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn integration(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn key(company_id: Uuid, name: &str, granted: &[&str]) -> IntegrationKey {
    IntegrationKey::new(
        company_id,
        name,
        permissions(granted),
        Uuid::now_v7(),
        &secret(1),
    )
    .unwrap()
}

pub const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
pub const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
pub const CLIENT_ID: &str = "https://claude.ai/oauth/mcp-oauth-client-metadata";
pub const REDIRECT_URI: &str = "https://claude.ai/api/mcp/auth_callback";
pub const RESOURCE: &str = "https://mcp.example.com/mcp";

pub fn policy() -> AssistantPolicy {
    AssistantPolicy {
        issuer: "https://api.example.com".to_string(),
        app_url: "https://app.example.com".to_string(),
        resource: RESOURCE.to_string(),
        redirects: RedirectAllowList::new(&[
            REDIRECT_URI.to_string(),
            "http://localhost/callback".to_string(),
        ])
        .unwrap(),
        multi_company: true,
    }
}

pub fn client_metadata() -> ClientMetadata {
    ClientMetadata {
        client_id: CLIENT_ID.to_string(),
        client_name: Some("Claude".to_string()),
        redirect_uris: vec![
            REDIRECT_URI.to_string(),
            "http://localhost/callback".to_string(),
        ],
        token_endpoint_auth_method: Some("none".to_string()),
    }
}

pub fn authorization_params() -> AuthorizationParams {
    AuthorizationParams {
        client_id: CLIENT_ID.to_string(),
        client_name: "Claude".to_string(),
        redirect_uri: REDIRECT_URI.to_string(),
        state: Some("xyz".to_string()),
        code_challenge: CHALLENGE.to_string(),
        scopes: vec![AssistantScope::Read],
        resource: RESOURCE.to_string(),
    }
}

pub fn pending_authorization() -> AssistantAuthorization {
    AssistantAuthorization::new(authorization_params(), shared_kernel::now()).unwrap()
}

pub fn allowed_authorization(
    user_id: Uuid,
    company_id: Uuid,
    code: &str,
) -> AssistantAuthorization {
    let mut authorization = pending_authorization();
    authorization
        .allow(
            user_id,
            vec![GrantCompany {
                company_id,
                scope: AssistantScope::Read,
            }],
            SecretHash::of(code),
            shared_kernel::now(),
        )
        .unwrap();
    authorization
}

pub fn assistant_company(company_id: Uuid, owner: bool, enabled: bool) -> AssistantCompany {
    AssistantCompany {
        company_id,
        name: "Cerealista Boa Safra".to_string(),
        owner,
        assistant_enabled: enabled,
    }
}

pub fn connection(user_id: Uuid, company_id: Uuid) -> AssistantConnection {
    connection_in(user_id, &[(company_id, AssistantScope::Read)])
}

pub fn connection_in(user_id: Uuid, companies: &[(Uuid, AssistantScope)]) -> AssistantConnection {
    let now = shared_kernel::now();
    AssistantConnection {
        id: Uuid::now_v7(),
        user_id,
        client_id: CLIENT_ID.to_string(),
        client_name: "Claude".to_string(),
        redirect_uri: Some(REDIRECT_URI.to_string()),
        resource: RESOURCE.to_string(),
        created_at: now,
        last_used_at: None,
        last_refreshed_at: None,
        revoked_at: None,
        revoked_reason: None,
        companies: companies
            .iter()
            .map(|(company_id, scope)| ConnectionCompany::new(*company_id, *scope, now))
            .collect(),
    }
}

pub fn token(connection: &AssistantConnection, kind: TokenKind) -> (String, AssistantToken) {
    let secret = Secret::generate(getrandom::fill).unwrap();
    AssistantToken::issue(connection.id, kind, &secret, shared_kernel::now())
}

pub struct SlowDirectory {
    pub users: FakeUserDirectory,
    pub delay: Duration,
    pub fails: bool,
}

#[async_trait::async_trait]
impl UserDirectory for SlowDirectory {
    async fn find_by_contact(
        &self,
        contact: &Contact,
    ) -> Result<Option<DirectoryUser>, UseCaseError> {
        tokio::time::sleep(self.delay).await;
        if self.fails {
            return Err(UseCaseError::Repository(RepositoryError::Unexpected(
                "connection lost".into(),
            )));
        }
        self.users.find_by_contact(contact).await
    }
}
