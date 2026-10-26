use std::collections::BTreeSet;
use std::convert::Infallible;
use std::sync::Arc;

use chrono::{TimeDelta, Utc};
use shared_kernel::value_objects::{Channel, Email, LoginCodePurpose, Permission, Phone};
use shared_kernel::{Actor, Caller, CallerKind};
use uuid::Uuid;

use crate::application::ports::user_directory::DirectoryUser;
use crate::enterprise::entities::integration_key::IntegrationKey;
use crate::enterprise::entities::login_code::{LoginCode, LoginCodeRecord};
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
use crate::enterprise::value_objects::secret::Secret;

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

pub fn sent_hours_ago(user_id: Uuid, hours: i64) -> LoginCode {
    let created_at = Utc::now() - TimeDelta::hours(hours);
    LoginCode::restore(LoginCodeRecord {
        id: Uuid::now_v7(),
        user_id,
        purpose: LoginCodePurpose::Login,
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
        phone: Phone::new(phone).unwrap(),
        confirmed,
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
