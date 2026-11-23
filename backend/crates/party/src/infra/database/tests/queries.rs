use chrono::Utc;
use shared_kernel::value_objects::{Email, PartnerType, Permission, Phone};
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, ana, bia, catalog, confirmed_user, create_outbox, registered_company};
use crate::application::queries::{
    Contact, find_companies, find_member_contacts, find_member_names, find_membership,
    find_partner_details, find_partner_ids_including_removed, find_partners, find_user_by_contact,
    find_user_contacts,
};
use crate::application::repositories::{
    CompanyRepository, MemberRepository, PartnerRepository, UserRepository,
};
use crate::enterprise::entities::company::tests::{company, with_member};
use crate::enterprise::entities::partner::tests::{address, fields};
use crate::enterprise::entities::user::tests::user_with;
use crate::enterprise::entities::{Partner, PartnerFields};
use crate::enterprise::value_objects::Role;
use crate::infra::database::{
    PgCompanyRepository, PgMemberRepository, PgPartnerRepository, PgUserRepository,
};

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_membership_gives_role_permissions_and_kind(pool: PgPool) {
    create_outbox(&pool).await;
    let companies = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = with_member(company(owner.id()), member.id(), Role::Restricted);
    registered_company(&pool, &company).await;
    let mut loaded = companies.find_by_id(company.id()).await.unwrap().unwrap();
    let member_id = loaded
        .members()
        .iter()
        .find(|m| m.user_id() == member.id())
        .unwrap()
        .id();
    loaded
        .change_member_access(
            member_id,
            Role::Restricted,
            vec![Permission::new("partner:read", crate::PERMISSIONS).unwrap()],
        )
        .unwrap();
    companies
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();

    let of_owner = find_membership(&pool, company.id(), owner.id())
        .await
        .unwrap()
        .unwrap();
    let of_member = find_membership(&pool, company.id(), member.id())
        .await
        .unwrap()
        .unwrap();

    assert!(of_owner.owner);
    assert!(of_owner.permissions.is_empty());
    assert_eq!(of_owner.kind, company.kind());
    assert!(!of_member.owner);
    assert_eq!(
        of_member.permissions.into_iter().collect::<Vec<_>>(),
        vec!["partner:read".to_string()]
    );
    assert!(
        find_membership(&pool, company.id(), Uuid::now_v7())
            .await
            .unwrap()
            .is_none()
    );

    let members = PgMemberRepository::new(pool.clone(), catalog());
    let named = members
        .find_membership(company.id(), member.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(named.company_name, company.name());
    assert_eq!(
        Some(named.membership),
        find_membership(&pool, company.id(), member.id())
            .await
            .unwrap()
    );
    assert!(
        members
            .find_membership(Uuid::now_v7(), member.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_removed_company_has_no_membership_contacts_or_summary(pool: PgPool) {
    create_outbox(&pool).await;
    let companies = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let company = company(owner.id());
    registered_company(&pool, &company).await;

    assert_eq!(
        find_companies(&pool, &[company.id()]).await.unwrap().len(),
        1
    );
    assert_eq!(
        find_member_contacts(&pool, company.id())
            .await
            .unwrap()
            .len(),
        1
    );

    let mut loaded = companies.find_by_id(company.id()).await.unwrap().unwrap();
    loaded.remove(Utc::now());
    companies
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();

    assert!(
        find_membership(&pool, company.id(), owner.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        find_companies(&pool, &[company.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_member_contacts(&pool, company.id())
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_companies_gives_the_summary(pool: PgPool) {
    create_outbox(&pool).await;
    let owner = ana(&pool).await;
    let company = company(owner.id());
    registered_company(&pool, &company).await;

    let found = find_companies(&pool, &[company.id(), Uuid::now_v7()])
        .await
        .unwrap();

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, company.name());
    assert_eq!(found[0].document, *company.document());
    assert_eq!(found[0].kind, company.kind());
    assert!(find_companies(&pool, &[]).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_member_contacts_flags_owners(pool: PgPool) {
    create_outbox(&pool).await;
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = with_member(company(owner.id()), member.id(), Role::Restricted);
    registered_company(&pool, &company).await;

    let contacts = find_member_contacts(&pool, company.id()).await.unwrap();

    assert_eq!(contacts.len(), 2);
    let of = |id: Uuid| contacts.iter().find(|c| c.user_id == id).unwrap();
    assert!(of(owner.id()).owner);
    assert!(!of(member.id()).owner);
    assert_eq!(of(member.id()).email, *member.email());
    assert_eq!(of(member.id()).phone, *member.phone());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_user_by_contact_includes_unconfirmed_users(pool: PgPool) {
    create_outbox(&pool).await;
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let pending = user_with("ana@example.com", "+5514999999999", "52998224725");
    users
        .register(&pending, &action(pending.id()), &[])
        .await
        .unwrap();
    let confirmed = bia(&pool).await;

    let by_email = find_user_by_contact(
        &pool,
        &Contact::Email(Email::new("ANA@example.com").unwrap()),
    )
    .await
    .unwrap()
    .unwrap();
    let by_phone = find_user_by_contact(
        &pool,
        &Contact::Phone(Phone::new("(14) 98888-7777").unwrap()),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(by_email.id, pending.id());
    assert!(!by_email.confirmed);
    assert_eq!(by_phone.id, confirmed.id());
    assert!(by_phone.confirmed);
    assert!(
        find_user_by_contact(
            &pool,
            &Contact::Email(Email::new("nobody@example.com").unwrap())
        )
        .await
        .unwrap()
        .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn removed_users_are_left_out(pool: PgPool) {
    create_outbox(&pool).await;
    let users = PgUserRepository::new(pool.clone(), super::catalog());
    let mut user = ana(&pool).await;
    let other = bia(&pool).await;
    user.remove(Utc::now());
    users.update(&user, &action(user.id())).await.unwrap();

    assert!(
        find_user_by_contact(&pool, &Contact::Email(user.email().clone()))
            .await
            .unwrap()
            .is_none()
    );
    let contacts = find_user_contacts(&pool, &[user.id(), other.id()])
        .await
        .unwrap();
    assert_eq!(contacts.len(), 1);
    assert_eq!(contacts[0].user_id, other.id());
    assert_eq!(contacts[0].name, other.name());
    assert!(find_user_contacts(&pool, &[]).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn partner_queries_filter_by_company_and_removal(pool: PgPool) {
    create_outbox(&pool).await;
    let partners = PgPartnerRepository::new(pool.clone());
    let owner = ana(&pool).await;
    let company = company(owner.id());
    registered_company(&pool, &company).await;
    let partner = Partner::new(
        company.id(),
        PartnerFields {
            types: vec![PartnerType::Producer, PartnerType::Customer],
            state_registration: Some("123456".into()),
            address: Some(address()),
            ..fields()
        },
    )
    .unwrap();
    partners
        .register(&partner, &action(partner.id()))
        .await
        .unwrap();

    let summaries = find_partners(&pool, company.id(), &[partner.id()])
        .await
        .unwrap();
    let details = find_partner_details(&pool, company.id(), &[partner.id()])
        .await
        .unwrap();

    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].name, partner.name());
    assert_eq!(summaries[0].types, partner.types());
    assert_eq!(details[0].document, *partner.document());
    assert_eq!(details[0].state_registration.as_deref(), Some("123456"));
    assert_eq!(details[0].address.as_ref(), partner.address());
    assert!(
        find_partners(&pool, Uuid::now_v7(), &[partner.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_partners(&pool, company.id(), &[])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_partner_details(&pool, company.id(), &[])
            .await
            .unwrap()
            .is_empty()
    );

    let mut removed = partner.clone();
    removed.remove(Utc::now());
    partners
        .update(&removed, &action(removed.id()))
        .await
        .unwrap();

    assert!(
        find_partners(&pool, company.id(), &[partner.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_partner_details(&pool, company.id(), &[partner.id()])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn partner_ids_including_removed_keep_removed_partners_but_not_purged_ones(pool: PgPool) {
    create_outbox(&pool).await;
    let partners = PgPartnerRepository::new(pool.clone());
    let owner = ana(&pool).await;
    let company = company(owner.id());
    registered_company(&pool, &company).await;
    let partner = Partner::new(company.id(), fields()).unwrap();
    partners
        .register(&partner, &action(partner.id()))
        .await
        .unwrap();
    sqlx::query("UPDATE party.partners SET deleted_at = now() WHERE id = $1")
        .bind(partner.id())
        .execute(&pool)
        .await
        .unwrap();
    let purged = Uuid::now_v7();

    let found = find_partner_ids_including_removed(&pool, company.id(), &[partner.id(), purged])
        .await
        .unwrap();

    assert_eq!(found, vec![partner.id()]);
    assert!(
        find_partners(&pool, company.id(), &[partner.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_partner_ids_including_removed(&pool, Uuid::now_v7(), &[partner.id()])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_partner_ids_including_removed(&pool, company.id(), &[])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_member_names_includes_removed_memberships_of_the_company_only(pool: PgPool) {
    create_outbox(&pool).await;
    let companies = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let former = bia(&pool).await;
    let stranger = confirmed_user(&pool, "caio@example.com", "+5514977776666", "39053344705").await;
    let company = with_member(company(owner.id()), former.id(), Role::Restricted);
    registered_company(&pool, &company).await;
    let elsewhere = with_member(company_of(stranger.id()), owner.id(), Role::Restricted);
    registered_company(&pool, &elsewhere).await;
    let mut loaded = companies.find_by_id(company.id()).await.unwrap().unwrap();
    let member_id = loaded
        .members()
        .iter()
        .find(|m| m.user_id() == former.id())
        .unwrap()
        .id();
    loaded.remove_member(member_id, Utc::now()).unwrap();
    companies
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();

    let names = find_member_names(
        &pool,
        company.id(),
        &[owner.id(), former.id(), stranger.id(), Uuid::now_v7()],
    )
    .await
    .unwrap();

    assert_eq!(names.len(), 2);
    assert_eq!(
        names.get(&owner.id()).map(String::as_str),
        Some(owner.name())
    );
    assert_eq!(
        names.get(&former.id()).map(String::as_str),
        Some(former.name())
    );
    assert!(
        find_member_names(&pool, company.id(), &[])
            .await
            .unwrap()
            .is_empty()
    );
}

fn company_of(owner_id: Uuid) -> crate::enterprise::entities::Company {
    crate::enterprise::entities::Company::new(
        "Cerealista Vale",
        shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
        shared_kernel::value_objects::CompanyKind::GrainMerchant,
        owner_id,
    )
    .unwrap()
}
