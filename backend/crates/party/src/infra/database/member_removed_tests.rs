use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, MemberRemoved, UserRemoved};
use shared_kernel::value_objects::{CompanyKind, Document};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::testing::{migrate, outbox_types};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::application::usecases::fixtures::{
    ana, anonymous, bruno, company_owned_by, owner_of, user_caller,
};
use crate::application::usecases::member::member_removed;
use crate::application::usecases::member::purge::{PurgeMemberRequest, PurgeMemberUseCase};
use crate::application::usecases::member::remove::{RemoveMemberRequest, RemoveMemberUseCase};
use crate::application::usecases::user::purge::{PurgeUserRequest, PurgeUserUseCase};
use crate::application::usecases::user::remove::{RemoveUserRequest, RemoveUserUseCase};
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::user::User;
use crate::enterprise::value_objects::member::role::Role;
use crate::infra::database::company_repository::PgCompanyRepository;
use crate::infra::database::user_repository::PgUserRepository;

struct Setup {
    pool: PgPool,
    ana: User,
    first: Company,
    second: Company,
    owner: Actor,
    users: Arc<PgUserRepository>,
    companies: Arc<PgCompanyRepository>,
}

fn action(id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&anonymous(), "party.test", "test", id)
}

async fn setup(pool: PgPool) -> Setup {
    migrate(&pool).await;
    let (bruno, ana) = (bruno(), ana());
    let users = Arc::new(PgUserRepository::new(pool.clone()));
    let companies = Arc::new(PgCompanyRepository::new(pool.clone()));
    for user in [&bruno, &ana] {
        users.register(user, &action(user.id()), &[]).await.unwrap();
    }
    let mut first = company_owned_by(bruno.id());
    let mut second = Company::new(
        "Fazenda Vizinha",
        Document::new("11444777000161").unwrap(),
        CompanyKind::Farm,
        bruno.id(),
    )
    .unwrap();
    for company in [&mut first, &mut second] {
        company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        companies
            .register(company, &action(company.id()))
            .await
            .unwrap();
    }
    let owner = owner_of(&first, bruno.id());
    Setup {
        pool,
        ana,
        first,
        second,
        owner,
        users,
        companies,
    }
}

async fn published(pool: &PgPool) -> Vec<MemberRemoved> {
    let payloads: Vec<serde_json::Value> =
        sqlx::query_scalar("SELECT payload FROM outbox.events WHERE event_type = 'MemberRemoved'")
            .fetch_all(pool)
            .await
            .unwrap();
    payloads
        .into_iter()
        .map(|payload| {
            serde_json::from_value::<EventEnvelope>(payload)
                .unwrap()
                .decode()
                .unwrap()
        })
        .collect()
}

async fn stored_deleted_at(s: &Setup, company_id: Uuid) -> Option<DateTime<Utc>> {
    sqlx::query_scalar(
        "SELECT deleted_at FROM party.members WHERE company_id = $1 AND user_id = $2",
    )
    .bind(company_id)
    .bind(s.ana.id())
    .fetch_one(&s.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_member_removed_added_again_and_purged_by_the_old_row_publishes_only_the_removal(
    pool: PgPool,
) {
    let s = setup(pool).await;
    let old = s.first.active_member_of(s.ana.id()).unwrap().id();
    RemoveMemberUseCase::new(s.companies.clone())
        .handle(&s.owner, RemoveMemberRequest { id: old })
        .await
        .unwrap();
    let removal = published(&s.pool).await;
    assert_eq!(removal.len(), 1);
    assert_eq!(removal[0].company_id, s.first.id());
    assert_eq!(removal[0].user_id, s.ana.id());
    assert_eq!(
        Some(removal[0].removed_at.timestamp_micros()),
        stored_deleted_at(&s, s.first.id())
            .await
            .map(|deleted_at| deleted_at.timestamp_micros())
    );
    let mut company = s.companies.find_by_id(s.first.id()).await.unwrap().unwrap();
    company
        .add_member(s.ana.id(), Role::Restricted, BTreeSet::new())
        .unwrap();
    s.companies
        .save(&company, &action(company.id()), &[])
        .await
        .unwrap();

    PurgeMemberUseCase::new(s.companies.clone())
        .handle(&s.owner, PurgeMemberRequest { id: old })
        .await
        .unwrap();

    assert_eq!(published(&s.pool).await, removal);
    let company = s.companies.find_by_id(s.first.id()).await.unwrap().unwrap();
    assert!(company.member(old).is_none());
    assert!(company.active_member_of(s.ana.id()).is_some());
}

#[sqlx::test(migrations = false)]
async fn purging_an_active_member_publishes_one(pool: PgPool) {
    let s = setup(pool).await;
    let id = s.first.active_member_of(s.ana.id()).unwrap().id();

    PurgeMemberUseCase::new(s.companies.clone())
        .handle(&s.owner, PurgeMemberRequest { id })
        .await
        .unwrap();

    let events = published(&s.pool).await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].company_id, s.first.id());
}

#[sqlx::test(migrations = false)]
async fn removing_a_user_of_two_companies_publishes_two_beside_user_removed(pool: PgPool) {
    let s = setup(pool).await;

    RemoveUserUseCase::new(s.users.clone(), s.companies.clone())
        .handle(&user_caller(s.ana.id()), RemoveUserRequest)
        .await
        .unwrap();

    let events = published(&s.pool).await;
    assert_eq!(events.len(), 2);
    for company in [&s.first, &s.second] {
        let event = events
            .iter()
            .find(|event| event.company_id == company.id())
            .unwrap();
        assert_eq!(event.user_id, s.ana.id());
        assert_eq!(
            Some(event.removed_at.timestamp_micros()),
            stored_deleted_at(&s, company.id())
                .await
                .map(|deleted_at| deleted_at.timestamp_micros())
        );
    }
    let types = outbox_types(&s.pool).await;
    assert_eq!(
        types.iter().filter(|kind| *kind == "UserRemoved").count(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn purging_a_user_publishes_one_per_membership_still_active(pool: PgPool) {
    let s = setup(pool).await;
    let id = s.first.active_member_of(s.ana.id()).unwrap().id();
    RemoveMemberUseCase::new(s.companies.clone())
        .handle(&s.owner, RemoveMemberRequest { id })
        .await
        .unwrap();

    PurgeUserUseCase::new(s.users.clone(), s.companies.clone())
        .handle(&user_caller(s.ana.id()), PurgeUserRequest)
        .await
        .unwrap();

    let events = published(&s.pool).await;
    assert_eq!(events.len(), 2);
    for company in [&s.first, &s.second] {
        assert_eq!(
            events
                .iter()
                .filter(|event| event.company_id == company.id())
                .count(),
            1
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_rolled_back_removal_publishes_nothing(pool: PgPool) {
    let s = setup(pool).await;
    let mut first = s.companies.find_by_id(s.first.id()).await.unwrap().unwrap();
    let mut stale = s
        .companies
        .find_by_id(s.second.id())
        .await
        .unwrap()
        .unwrap();
    let mut current = stale.clone();
    current.rename("Fazenda Mudada").unwrap();
    s.companies
        .save(&current, &action(current.id()), &[])
        .await
        .unwrap();
    let caller = user_caller(s.ana.id());
    let mut events = vec![EventEnvelope::new(
        &caller,
        &UserRemoved {
            user_id: s.ana.id(),
        },
    )];
    for company in [&mut first, &mut stale] {
        let member = company.remove_member_of(s.ana.id()).unwrap().unwrap();
        events.push(member_removed(
            &caller,
            member,
            member.deleted_at().unwrap(),
        ));
    }
    let mut gone = s.ana.clone();
    gone.remove();
    let before = outbox_types(&s.pool).await;

    let result = s
        .users
        .remove(&gone, &[first, stale], &action(gone.id()), &events)
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    assert_eq!(outbox_types(&s.pool).await, before);
    for company in [&s.first, &s.second] {
        assert_eq!(stored_deleted_at(&s, company.id()).await, None);
    }
}

#[sqlx::test(migrations = false)]
async fn removing_the_same_member_at_the_same_time_publishes_one(pool: PgPool) {
    let s = setup(pool).await;
    let id = s.first.active_member_of(s.ana.id()).unwrap().id();
    let usecase = RemoveMemberUseCase::new(s.companies.clone());

    let (a, b) = tokio::join!(
        usecase.handle(&s.owner, RemoveMemberRequest { id }),
        usecase.handle(&s.owner, RemoveMemberRequest { id })
    );

    let refused = match (a, b) {
        (Ok(_), Err(error)) | (Err(error), Ok(_)) => error,
        _ => panic!("exactly one removal must win"),
    };
    assert!(matches!(
        refused,
        UseCaseError::NotFound("member") | UseCaseError::Repository(RepositoryError::Conflict(_))
    ));
    assert_eq!(published(&s.pool).await.len(), 1);
}
