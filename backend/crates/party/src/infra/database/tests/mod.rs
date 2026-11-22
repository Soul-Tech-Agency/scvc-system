mod companies;
mod members;
mod partners;
mod queries;
mod user_purge_requests;
mod users;

use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Caller, CallerKind};
use sqlx::PgPool;
use uuid::Uuid;

use super::{PgCompanyRepository, PgUserPurgeRequestRepository, PgUserRepository};
use crate::application::repositories::{
    CompanyRepository, UserPurgeRequestRepository, UserRepository,
};
use crate::enterprise::entities::user::tests::user_with;
use crate::enterprise::entities::user_purge_request::tests::scheduled;
use crate::enterprise::entities::{Company, User, UserPurgeRequest};

pub(super) fn catalog() -> Arc<[&'static str]> {
    crate::PERMISSIONS.into()
}

pub(super) fn action(entity_id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), "party.test", "test", entity_id)
}

pub(super) fn caller() -> Caller {
    Caller::new(None, CallerKind::Anonymous)
}

const OUTBOX_MIGRATION: &str =
    include_str!("../../../../../../app/migrations/20261120000000_create_outbox_events.up.sql");

pub(super) async fn create_outbox(pool: &PgPool) {
    sqlx::raw_sql("CREATE SCHEMA outbox")
        .execute(pool)
        .await
        .unwrap();
    sqlx::raw_sql(OUTBOX_MIGRATION).execute(pool).await.unwrap();
}

pub(super) async fn outbox_types(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY created_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

pub(super) async fn confirmed_user(
    pool: &PgPool,
    email: &str,
    phone: &str,
    document: &str,
) -> User {
    let mut user = user_with(email, phone, document);
    user.confirm(Utc::now());
    PgUserRepository::new(pool.clone(), catalog())
        .register(&user, &action(user.id()), &[])
        .await
        .unwrap();
    user
}

pub(super) async fn ana(pool: &PgPool) -> User {
    confirmed_user(pool, "ana@example.com", "+5514999999999", "52998224725").await
}

pub(super) async fn bia(pool: &PgPool) -> User {
    confirmed_user(pool, "bia@example.com", "+5514988887777", "11222333000181").await
}

pub(super) async fn registered_company(pool: &PgPool, company: &Company) {
    PgCompanyRepository::new(pool.clone(), catalog())
        .register(company, &action(company.id()), &[])
        .await
        .unwrap();
}

pub(super) fn event(user_id: Uuid) -> EventEnvelope {
    EventEnvelope::new(&caller(), &shared_kernel::events::UserRemoved { user_id })
}

pub(super) async fn scheduled_purge(pool: &PgPool, user_id: Uuid) -> UserPurgeRequest {
    let request = scheduled(user_id, Utc::now() - chrono::Duration::minutes(1));
    PgUserPurgeRequestRepository::new(pool.clone())
        .register(&request, None, &action(request.id()), &[])
        .await
        .unwrap();
    request
}
