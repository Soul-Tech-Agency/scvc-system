use chrono::Utc;
use shared_kernel::PageRequest;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, ana, bia, catalog, create_outbox, registered_company};
use crate::application::repositories::{CompanyRepository, MemberRepository};
use crate::enterprise::entities::company::tests::{company, with_member};
use crate::enterprise::value_objects::Role;
use crate::infra::database::{PgCompanyRepository, PgMemberRepository};

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn finds_a_member_with_its_users_contacts(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgMemberRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let company = company(owner.id());
    registered_company(&pool, &company).await;
    let member_id = company.members()[0].id();

    let details = repository
        .find_by_id(company.id(), member_id)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(details.name, "Ana");
    assert_eq!(details.email, *owner.email());
    assert_eq!(details.phone.as_ref(), Some(owner.phone()));
    assert_eq!(details.member.role(), Role::Owner);
    assert!(
        repository
            .find_by_id(Uuid::now_v7(), member_id)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn list_leaves_out_removed_members(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgMemberRepository::new(pool.clone(), catalog());
    let companies = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = with_member(company(owner.id()), member.id(), Role::Restricted);
    registered_company(&pool, &company).await;

    let page = repository
        .list(company.id(), &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items[0].member.user_id(), member.id());

    let mut loaded = companies.find_by_id(company.id()).await.unwrap().unwrap();
    loaded.remove_user(member.id(), Utc::now()).unwrap();
    companies
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();

    let page = repository
        .list(company.id(), &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].member.user_id(), owner.id());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_member_list_has_an_index_by_company(pool: PgPool) {
    create_outbox(&pool).await;
    let definition: String = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE schemaname = 'party' AND indexname = 'members_company_idx'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(
        definition,
        "CREATE INDEX members_company_idx ON party.members USING btree (company_id, created_at, id)"
    );
}
