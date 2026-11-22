use chrono::{Duration, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::{Channel, Document, Email, Phone};
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    action, ana, bia, create_outbox, event, outbox_types, registered_company, scheduled_purge,
};
use crate::application::repositories::{
    CompanyRepository, UserPurgeRequestRepository, UserRepository,
};
use crate::enterprise::entities::User;
use crate::enterprise::entities::company::tests::company;
use crate::enterprise::entities::user::tests::user_with;
use crate::enterprise::value_objects::Role;
use crate::infra::database::{PgCompanyRepository, PgUserRepository};

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn register_saves_the_user_with_its_events(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let user = user_with("ana@example.com", "+5514999999999", "52998224725");

    repository
        .register(&user, &action(user.id()), &[event(user.id())])
        .await
        .unwrap();

    let found = repository.find_by_id(user.id()).await.unwrap().unwrap();
    assert_eq!(found.id(), user.id());
    assert_eq!(found.email(), user.email());
    assert!(!found.is_confirmed());
    let mut types = outbox_types(&pool).await;
    types.sort();
    assert_eq!(
        types,
        vec!["ActionPerformed".to_string(), "UserRemoved".to_string()]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn exists_checks_only_users_not_removed(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let mut user = ana(&pool).await;

    assert!(repository.exists_email(user.email()).await.unwrap());
    assert!(repository.exists_phone(user.phone()).await.unwrap());
    assert!(repository.exists_document(user.document()).await.unwrap());

    user.remove(Utc::now());
    repository.update(&user, &action(user.id())).await.unwrap();

    assert!(!repository.exists_email(user.email()).await.unwrap());
    assert!(!repository.exists_phone(user.phone()).await.unwrap());
    assert!(!repository.exists_document(user.document()).await.unwrap());
    assert!(repository.find_by_id(user.id()).await.unwrap().is_none());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_unique_index_rejects_a_second_active_email(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    ana(&pool).await;
    let other = User::new(
        "Outra",
        Email::new("ana@example.com").unwrap(),
        Phone::new("+5511911112222").unwrap(),
        Document::new("12ABC34501DE35").unwrap(),
    )
    .unwrap();

    let result = repository.register(&other, &action(other.id()), &[]).await;

    assert!(matches!(
        result,
        Err(shared_kernel::RepositoryError::Conflict(constraint)) if constraint == "users_email_key"
    ));
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn confirm_writes_once_per_inbox_entry(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let mut user = user_with("ana@example.com", "+5514999999999", "52998224725");
    repository
        .register(&user, &action(user.id()), &[])
        .await
        .unwrap();
    user.confirm(Utc::now());
    let entry = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "party.UserConfirmed",
    };

    assert!(
        repository
            .confirm(&user, &entry, &action(user.id()))
            .await
            .unwrap()
    );
    assert!(
        !repository
            .confirm(&user, &entry, &action(user.id()))
            .await
            .unwrap()
    );

    assert!(
        repository
            .find_by_id(user.id())
            .await
            .unwrap()
            .unwrap()
            .is_confirmed()
    );
    assert_eq!(outbox_types(&pool).await.len(), 2);
    assert!(!repository.record_inbox(&entry).await.unwrap());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn confirm_of_a_confirmed_user_records_only_the_inbox_entry(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let mut user = user_with("ana@example.com", "+5514999999999", "52998224725");
    repository
        .register(&user, &action(user.id()), &[])
        .await
        .unwrap();
    user.confirm(Utc::now());
    let first = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "party.UserConfirmed",
    };
    let second = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "party.UserConfirmed",
    };
    repository
        .confirm(&user, &first, &action(user.id()))
        .await
        .unwrap();

    assert!(
        repository
            .confirm(&user, &second, &action(user.id()))
            .await
            .unwrap()
    );

    assert_eq!(outbox_types(&pool).await.len(), 2);
    assert!(!repository.record_inbox(&second).await.unwrap());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn finds_users_unconfirmed_before_the_cutoff(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let pending = user_with("ana@example.com", "+5514999999999", "52998224725");
    repository
        .register(&pending, &action(pending.id()), &[])
        .await
        .unwrap();
    bia(&pool).await;

    let before = repository
        .find_unconfirmed_before(Utc::now() + Duration::seconds(1))
        .await
        .unwrap();
    let none = repository
        .find_unconfirmed_before(Utc::now() - Duration::hours(1))
        .await
        .unwrap();

    assert_eq!(
        before.iter().map(User::id).collect::<Vec<_>>(),
        vec![pending.id()]
    );
    assert!(none.is_empty());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_unconfirmed_skips_a_confirmed_user(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let pending = user_with("ana@example.com", "+5514999999999", "52998224725");
    repository
        .register(&pending, &action(pending.id()), &[])
        .await
        .unwrap();
    let confirmed = bia(&pool).await;

    assert!(
        repository
            .purge_unconfirmed(&pending, &action(pending.id()), &[event(pending.id())])
            .await
            .unwrap()
    );
    assert!(
        !repository
            .purge_unconfirmed(
                &confirmed,
                &action(confirmed.id()),
                &[event(confirmed.id())]
            )
            .await
            .unwrap()
    );

    assert!(repository.find_by_id(pending.id()).await.unwrap().is_none());
    assert!(
        repository
            .find_by_id(confirmed.id())
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        outbox_types(&pool)
            .await
            .iter()
            .filter(|t| *t == "UserRemoved")
            .count(),
        1
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn remove_writes_the_user_and_its_memberships(pool: PgPool) {
    create_outbox(&pool).await;
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let companies = PgCompanyRepository::new(pool.clone(), super::catalog());
    let owner = ana(&pool).await;
    let mut member = bia(&pool).await;
    let company = crate::enterprise::entities::company::tests::with_member(
        company(owner.id()),
        member.id(),
        Role::Restricted,
    );
    registered_company(&pool, &company).await;

    let mut loaded = companies.find_by_user(member.id()).await.unwrap();
    loaded[0].remove_user(member.id(), Utc::now()).unwrap();
    member.remove(Utc::now());
    users
        .remove(
            &member,
            &loaded,
            &action(member.id()),
            &[event(member.id())],
        )
        .await
        .unwrap();

    let stored = companies.find_by_id(company.id()).await.unwrap().unwrap();
    assert!(
        !stored
            .members()
            .iter()
            .any(|m| m.user_id() == member.id() && m.is_active())
    );
    assert_eq!(stored.version(), 1);
    assert!(users.find_by_id(member.id()).await.unwrap().is_none());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn remove_writes_nothing_when_a_company_changed(pool: PgPool) {
    create_outbox(&pool).await;
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let companies = PgCompanyRepository::new(pool.clone(), super::catalog());
    let owner = ana(&pool).await;
    let mut member = bia(&pool).await;
    let company = crate::enterprise::entities::company::tests::with_member(
        company(owner.id()),
        member.id(),
        Role::Restricted,
    );
    registered_company(&pool, &company).await;
    let mut stale = companies.find_by_user(member.id()).await.unwrap();
    let mut renamed = stale[0].clone();
    renamed.rename("Outro nome").unwrap();
    companies
        .save(&renamed, &action(renamed.id()), &[])
        .await
        .unwrap();

    stale[0].remove_user(member.id(), Utc::now()).unwrap();
    member.remove(Utc::now());
    let result = users
        .remove(&member, &stale, &action(member.id()), &[event(member.id())])
        .await;

    assert!(matches!(
        result,
        Err(shared_kernel::RepositoryError::Conflict(_))
    ));
    assert!(users.find_by_id(member.id()).await.unwrap().is_some());
    assert_eq!(
        outbox_types(&pool)
            .await
            .iter()
            .filter(|t| *t == "UserRemoved")
            .count(),
        0
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_deletes_the_user_and_every_membership(pool: PgPool) {
    create_outbox(&pool).await;
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let companies = PgCompanyRepository::new(pool.clone(), super::catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = crate::enterprise::entities::company::tests::with_member(
        company(owner.id()),
        member.id(),
        Role::Restricted,
    );
    registered_company(&pool, &company).await;

    let purge_request = scheduled_purge(&pool, member.id()).await;

    let mut loaded = companies.find_by_user(member.id()).await.unwrap();
    loaded[0].purge_user(member.id()).unwrap();
    let purged = users
        .purge(
            &member,
            &loaded,
            purge_request.id(),
            &action(member.id()),
            &[event(member.id())],
        )
        .await
        .unwrap();

    assert!(purged);
    let requests: i64 =
        sqlx::query_scalar("SELECT count(*) FROM party.user_purge_requests WHERE user_id = $1")
            .bind(member.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(requests, 0);
    let stored = companies.find_by_id(company.id()).await.unwrap().unwrap();
    assert_eq!(stored.members().len(), 1);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM party.users WHERE id = $1")
        .bind(member.id())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_writes_nothing_without_a_scheduled_request(pool: PgPool) {
    create_outbox(&pool).await;
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let member = bia(&pool).await;
    let mut canceled = scheduled_purge(&pool, member.id()).await;
    canceled.cancel();
    crate::infra::database::PgUserPurgeRequestRepository::new(pool.clone())
        .update(
            &canceled,
            crate::enterprise::value_objects::UserPurgeStatus::Scheduled,
            &action(canceled.id()),
            None,
        )
        .await
        .unwrap();
    let before = outbox_types(&pool).await.len();

    let purged = users
        .purge(
            &member,
            &[],
            canceled.id(),
            &action(member.id()),
            &[event(member.id())],
        )
        .await
        .unwrap();

    assert!(!purged);
    assert!(users.find_by_id(member.id()).await.unwrap().is_some());
    assert_eq!(outbox_types(&pool).await.len(), before);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_deletes_a_membership_the_user_had_left(pool: PgPool) {
    create_outbox(&pool).await;
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let companies = PgCompanyRepository::new(pool.clone(), super::catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = crate::enterprise::entities::company::tests::with_member(
        company(owner.id()),
        member.id(),
        Role::Restricted,
    );
    registered_company(&pool, &company).await;
    let mut left = companies.find_by_id(company.id()).await.unwrap().unwrap();
    left.remove_user(member.id(), Utc::now()).unwrap();
    companies
        .save(&left, &action(company.id()), &[])
        .await
        .unwrap();

    let purge_request = scheduled_purge(&pool, member.id()).await;

    let mut loaded = companies.find_by_user(member.id()).await.unwrap();
    assert_eq!(loaded.len(), 1);
    loaded[0].purge_user(member.id()).unwrap();
    let result = users
        .purge(
            &member,
            &loaded,
            purge_request.id(),
            &action(member.id()),
            &[event(member.id())],
        )
        .await;

    assert!(result.unwrap());
    let memberships: i64 =
        sqlx::query_scalar("SELECT count(*) FROM party.members WHERE user_id = $1")
            .bind(member.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(memberships, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_by_user_includes_a_removed_company(pool: PgPool) {
    create_outbox(&pool).await;
    let companies = PgCompanyRepository::new(pool.clone(), super::catalog());
    let owner = ana(&pool).await;
    let company = company(owner.id());
    registered_company(&pool, &company).await;
    let mut removed = companies.find_by_id(company.id()).await.unwrap().unwrap();
    removed.remove(Utc::now());
    companies
        .save(&removed, &action(company.id()), &[])
        .await
        .unwrap();

    let found = companies.find_by_user(owner.id()).await.unwrap();

    assert_eq!(found.len(), 1);
    assert!(found[0].deleted_at().is_some());
    assert!(found[0].is_sole_owner(owner.id()));
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_removed_user_is_not_found(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let mut user = ana(&pool).await;
    user.remove(Utc::now());
    repository
        .remove(&user, &[], &action(user.id()), &[event(user.id())])
        .await
        .unwrap();

    assert!(repository.find_by_id(user.id()).await.unwrap().is_none());
    assert!(!repository.exists_email(user.email()).await.unwrap());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_unconfirmed_writes_its_action_and_event(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let user = user_with("ana@example.com", "+5514999999999", "52998224725");
    repository
        .register(&user, &action(user.id()), &[])
        .await
        .unwrap();

    let purged = repository
        .purge_unconfirmed(&user, &action(user.id()), &[event(user.id())])
        .await
        .unwrap();

    assert!(purged);
    assert!(repository.find_by_id(user.id()).await.unwrap().is_none());
    let mut types = outbox_types(&pool).await;
    types.sort();
    assert_eq!(
        types,
        vec!["ActionPerformed", "ActionPerformed", "UserRemoved"]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn update_never_brings_back_a_removed_user(pool: PgPool) {
    create_outbox(&pool).await;
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let mut user = ana(&pool).await;
    let mut stale = user.clone();
    user.remove(Utc::now());
    users
        .remove(&user, &[], &action(user.id()), &[])
        .await
        .unwrap();

    stale.rename("Outro nome").unwrap();
    let result = users.update(&stale, &action(stale.id())).await;

    assert!(matches!(
        result,
        Err(shared_kernel::RepositoryError::Conflict(_))
    ));
    assert!(users.find_by_id(user.id()).await.unwrap().is_none());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn verify_contact_saves_the_time_once_per_inbox_entry(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let mut user = user_with("ana@example.com", "+5514999999999", "52998224725");
    repository
        .register(&user, &action(user.id()), &[])
        .await
        .unwrap();
    let at = Utc::now() - Duration::minutes(1);
    assert!(user.verify_contact(Channel::WhatsApp, "+5514999999999", at));
    let entry = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "party.ContactVerified",
    };

    assert!(
        repository
            .verify_contact(&user, Channel::WhatsApp, &entry, &action(user.id()))
            .await
            .unwrap()
    );
    assert!(
        !repository
            .verify_contact(&user, Channel::WhatsApp, &entry, &action(user.id()))
            .await
            .unwrap()
    );

    let found = repository.find_by_id(user.id()).await.unwrap().unwrap();
    assert_eq!(
        found.phone_verified_at().map(|t| t.timestamp_micros()),
        Some(at.timestamp_micros())
    );
    assert_eq!(found.email_verified_at(), None);
    assert_eq!(outbox_types(&pool).await.len(), 2);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn verify_contact_skips_a_contact_changed_meanwhile(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgUserRepository::new(pool.clone(), super::catalog());
    let stored = user_with("ana@example.com", "+5514999999999", "52998224725");
    repository
        .register(&stored, &action(stored.id()), &[])
        .await
        .unwrap();
    let mut stale = User::restore(
        stored.id(),
        stored.name().to_string(),
        Email::new("old@example.com").unwrap(),
        stored.phone().clone(),
        stored.document().clone(),
        stored.confirmed_at(),
        None,
        None,
        stored.created_at(),
        None,
    )
    .unwrap();
    assert!(stale.verify_contact(Channel::Email, "old@example.com", Utc::now()));
    let entry = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "party.ContactVerified",
    };

    assert!(
        repository
            .verify_contact(&stale, Channel::Email, &entry, &action(stored.id()))
            .await
            .unwrap()
    );

    let found = repository.find_by_id(stored.id()).await.unwrap().unwrap();
    assert_eq!(found.email_verified_at(), None);
    assert_eq!(outbox_types(&pool).await.len(), 1);
}
