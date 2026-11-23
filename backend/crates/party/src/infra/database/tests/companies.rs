use chrono::Utc;
use shared_kernel::value_objects::Permission;
use shared_kernel::{PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, ana, bia, catalog, create_outbox, outbox_types, registered_company};
use crate::application::repositories::CompanyRepository;
use crate::enterprise::entities::Company;
use crate::enterprise::entities::company::tests::{company, with_member};
use crate::enterprise::value_objects::Role;
use crate::infra::database::PgCompanyRepository;

fn member_of(company: &Company, user_id: Uuid) -> Uuid {
    company
        .members()
        .iter()
        .find(|m| m.user_id() == user_id)
        .unwrap()
        .id()
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn register_saves_the_company_with_its_owner(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let company = company(owner.id());

    registered_company(&pool, &company).await;

    let found = repository.find_by_id(company.id()).await.unwrap().unwrap();
    assert_eq!(found.name(), company.name());
    assert_eq!(found.document(), company.document());
    assert_eq!(found.kind(), company.kind());
    assert_eq!(found.version(), 0);
    assert_eq!(found.members().len(), 1);
    assert!(found.is_owner(owner.id()));
    assert!(
        repository
            .exists_document(company.document())
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn save_keeps_members_and_permissions(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = with_member(company(owner.id()), member.id(), Role::Restricted);
    registered_company(&pool, &company).await;

    let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
    let member_id = member_of(&loaded, member.id());
    loaded
        .change_member_access(
            member_id,
            Role::Restricted,
            vec![
                Permission::new("partner:read", crate::PERMISSIONS).unwrap(),
                Permission::new("member:read", crate::PERMISSIONS).unwrap(),
            ],
        )
        .unwrap();
    repository
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();

    let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
    let permissions: Vec<&str> = stored
        .member(member_id)
        .unwrap()
        .permissions()
        .iter()
        .map(|p| p.as_str())
        .collect();
    assert_eq!(permissions, vec!["member:read", "partner:read"]);
    assert_eq!(stored.version(), 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_stored_permission_left_out_of_the_catalog_is_skipped(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = with_member(company(owner.id()), member.id(), Role::Restricted);
    registered_company(&pool, &company).await;
    let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
    let member_id = member_of(&loaded, member.id());
    loaded
        .change_member_access(
            member_id,
            Role::Restricted,
            vec![
                Permission::new("partner:read", crate::PERMISSIONS).unwrap(),
                Permission::new("member:read", crate::PERMISSIONS).unwrap(),
            ],
        )
        .unwrap();
    repository
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();
    let narrowed: Vec<&'static str> = crate::PERMISSIONS
        .iter()
        .copied()
        .filter(|p| *p != "member:read")
        .collect();
    let narrowed_repository = PgCompanyRepository::new(pool.clone(), narrowed.into());

    let stored = narrowed_repository
        .find_by_id(company.id())
        .await
        .unwrap()
        .unwrap();

    let permissions: Vec<&str> = stored
        .member(member_id)
        .unwrap()
        .permissions()
        .iter()
        .map(|p| p.as_str())
        .collect();
    assert_eq!(permissions, vec!["partner:read"]);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn save_keeps_a_stored_permission_left_out_of_the_catalog(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = with_member(company(owner.id()), member.id(), Role::Restricted);
    registered_company(&pool, &company).await;
    let member_id = member_of(&company, member.id());
    sqlx::query(
        "INSERT INTO party.member_permissions (member_id, permission) VALUES ($1, 'retired:read')",
    )
    .bind(member_id)
    .execute(&pool)
    .await
    .unwrap();

    let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
    loaded
        .change_member_access(
            member_id,
            Role::Restricted,
            vec![Permission::new("partner:read", crate::PERMISSIONS).unwrap()],
        )
        .unwrap();
    repository
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();

    let stored: Vec<String> = sqlx::query_scalar(
        "SELECT permission FROM party.member_permissions WHERE member_id = $1 ORDER BY permission",
    )
    .bind(member_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stored, vec!["partner:read", "retired:read"]);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_kept_permission_is_in_effect_again_when_it_comes_back_to_the_catalog(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = with_member(company(owner.id()), member.id(), Role::Restricted);
    registered_company(&pool, &company).await;
    let member_id = member_of(&company, member.id());
    sqlx::query(
        "INSERT INTO party.member_permissions (member_id, permission) VALUES ($1, 'retired:read')",
    )
    .bind(member_id)
    .execute(&pool)
    .await
    .unwrap();

    let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
    loaded
        .change_member_access(
            member_id,
            Role::Restricted,
            vec![Permission::new("partner:update", crate::PERMISSIONS).unwrap()],
        )
        .unwrap();
    repository
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();
    let mut wider: Vec<&'static str> = crate::PERMISSIONS.to_vec();
    wider.push("retired:read");
    let reloaded = PgCompanyRepository::new(pool.clone(), wider.into())
        .find_by_id(company.id())
        .await
        .unwrap()
        .unwrap();

    let permissions: Vec<&str> = reloaded
        .member(member_id)
        .unwrap()
        .permissions()
        .iter()
        .map(|p| p.as_str())
        .collect();
    assert_eq!(permissions, vec!["partner:update", "retired:read"]);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn save_deletes_a_purged_member(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = with_member(company(owner.id()), member.id(), Role::Restricted);
    registered_company(&pool, &company).await;

    let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
    let member_id = member_of(&loaded, member.id());
    loaded.purge_member(member_id).unwrap();
    repository
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();

    let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
    assert!(stored.member(member_id).is_none());
    assert_eq!(stored.members().len(), 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn save_with_a_stale_version_is_a_conflict(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let company = company(owner.id());
    registered_company(&pool, &company).await;
    let mut first = repository.find_by_id(company.id()).await.unwrap().unwrap();
    let mut second = first.clone();

    first.rename("Primeiro").unwrap();
    repository
        .save(&first, &action(first.id()), &[])
        .await
        .unwrap();
    second.rename("Segundo").unwrap();
    let result = repository
        .save(&second, &action(second.id()), &[super::event(owner.id())])
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
    assert_eq!(stored.name(), "Primeiro");
    assert!(
        !outbox_types(&pool)
            .await
            .contains(&"UserRemoved".to_string())
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_removed_company_is_kept_for_its_users_but_not_found(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let company = company(owner.id());
    registered_company(&pool, &company).await;
    let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
    loaded.remove(Utc::now());
    repository
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();

    assert!(repository.find_by_id(company.id()).await.unwrap().is_none());
    assert!(
        !repository
            .exists_document(company.document())
            .await
            .unwrap()
    );
    let of_user = repository.find_by_user(owner.id()).await.unwrap();
    assert_eq!(of_user.len(), 1);
    assert!(of_user[0].is_owner(owner.id()));
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn list_by_member_pages_the_active_memberships(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let other = bia(&pool).await;
    let first = company(owner.id());
    registered_company(&pool, &first).await;
    let mut second = Company::new(
        "Cerealista",
        shared_kernel::value_objects::Document::new("12ABC34501DE35").unwrap(),
        shared_kernel::value_objects::CompanyKind::GrainMerchant,
        owner.id(),
    )
    .unwrap();
    registered_company(&pool, &second).await;
    let foreign = Company::new(
        "De outro",
        shared_kernel::value_objects::Document::new("52998224725").unwrap(),
        shared_kernel::value_objects::CompanyKind::Farm,
        other.id(),
    )
    .unwrap();
    registered_company(&pool, &foreign).await;

    let page = repository
        .list_by_member(owner.id(), &PageRequest::new(Some(1), Some(1)).unwrap())
        .await
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id(), second.id());

    second = repository.find_by_id(second.id()).await.unwrap().unwrap();
    second.remove(Utc::now());
    repository
        .save(&second, &action(second.id()), &[])
        .await
        .unwrap();
    let page = repository
        .list_by_member(owner.id(), &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id(), first.id());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_own_membership_reads_only_the_stored_permissions_in_the_catalog_and_active_members(
    pool: PgPool,
) {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use shared_kernel::value_objects::{CompanyKind, PermissionKinds};
    use shared_kernel::{Actor, UseCaseError};

    use crate::application::usecases::member::get_own::{
        GetOwnMembershipRequest, GetOwnMembershipUseCase,
    };

    create_outbox(&pool).await;
    let repository = PgCompanyRepository::new(pool.clone(), catalog());
    let owner = ana(&pool).await;
    let member = bia(&pool).await;
    let company = with_member(company(owner.id()), member.id(), Role::Restricted);
    registered_company(&pool, &company).await;
    let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
    let member_id = member_of(&loaded, member.id());
    loaded
        .change_member_access(
            member_id,
            Role::Restricted,
            vec![
                Permission::new("partner:read", crate::PERMISSIONS).unwrap(),
                Permission::new("member:read", crate::PERMISSIONS).unwrap(),
            ],
        )
        .unwrap();
    repository
        .save(&loaded, &action(loaded.id()), &[])
        .await
        .unwrap();
    let narrowed: Arc<[&'static str]> = crate::PERMISSIONS
        .iter()
        .copied()
        .filter(|p| *p != "member:read")
        .collect();
    let kinds = PermissionKinds::new(
        crate::PERMISSIONS
            .iter()
            .map(|p| (*p, &[CompanyKind::Farm, CompanyKind::GrainMerchant][..])),
    );
    let usecase = GetOwnMembershipUseCase::new(
        Arc::new(crate::infra::database::PgMemberRepository::new(
            pool.clone(),
            narrowed.clone(),
        )),
        narrowed.clone(),
        kinds,
    );
    let as_member = Actor::user(
        None,
        member.id(),
        company.id(),
        false,
        BTreeSet::from(["partner:read".to_string(), "member:read".to_string()]),
    );

    let own = usecase
        .handle(&as_member, GetOwnMembershipRequest)
        .await
        .unwrap()
        .data;
    let as_owner = usecase
        .handle(
            &Actor::user(None, owner.id(), company.id(), true, BTreeSet::new()),
            GetOwnMembershipRequest,
        )
        .await
        .unwrap()
        .data;

    assert_eq!(own.company_id, company.id());
    assert_eq!(own.company_kind, CompanyKind::Farm);
    assert_eq!(own.role, Role::Restricted);
    assert_eq!(own.permissions, vec!["partner:read"]);
    let mut expected: Vec<String> = narrowed.iter().map(|p| p.to_string()).collect();
    expected.sort();
    assert_eq!(as_owner.permissions, expected);

    let mut reloaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
    reloaded.remove_member(member_id, Utc::now()).unwrap();
    repository
        .save(&reloaded, &action(reloaded.id()), &[])
        .await
        .unwrap();
    let after_leaving = usecase.handle(&as_member, GetOwnMembershipRequest).await;
    let other = crate::enterprise::entities::company::tests::company(member.id());
    let other = Company::restore(
        other.id(),
        "Outra".into(),
        shared_kernel::value_objects::Document::new("52998224725").unwrap(),
        other.kind(),
        other.version(),
        other.created_at(),
        None,
        other.members().to_vec(),
    )
    .unwrap();
    registered_company(&pool, &other).await;
    let owner_elsewhere = usecase
        .handle(
            &Actor::user(None, owner.id(), other.id(), true, BTreeSet::new()),
            GetOwnMembershipRequest,
        )
        .await;

    assert!(matches!(after_leaving, Err(UseCaseError::Forbidden(_))));
    assert!(matches!(owner_elsewhere, Err(UseCaseError::Forbidden(_))));
}
