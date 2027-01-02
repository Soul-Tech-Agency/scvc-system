pub mod company_link_repository;
pub mod company_repository;
pub mod contact_change_repository;
pub mod export;
pub mod member_repository;
pub mod partner_document_repository;
pub mod partner_repository;
pub mod payment_account_repository;
pub mod queries;
#[cfg(test)]
mod stored_values_tests;
pub mod user_repository;
pub mod write_idempotency;

#[cfg(test)]
mod member_removed_tests;
#[cfg(test)]
mod migration_tests;
#[cfg(test)]
mod partner_document_migration_tests;
#[cfg(test)]
mod partner_documents_fill_migration_tests;
#[cfg(test)]
mod partner_documents_resync_migration_tests;
#[cfg(test)]
mod partner_phone_migration_tests;
#[cfg(test)]
mod phone_migration_tests;
#[cfg(test)]
mod proven_phone_migration_tests;
#[cfg(test)]
mod qa_partner_incomplete_tests;

use shared_kernel::value_objects::{Email, Permission};
use shared_kernel::{DomainError, RepositoryError};

const INBOX: &str = "party.inbox";

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn stored_email(email: Option<&str>) -> Result<Option<Email>, RepositoryError> {
    email.map(Email::new).transpose().map_err(corrupt)
}

fn stored_permission(value: &str) -> Result<Permission, DomainError> {
    Permission::new(value, &[value])
}

#[cfg(test)]
pub(crate) mod testing {
    use sqlx::PgPool;

    pub async fn migrate(pool: &PgPool) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(pool).await.unwrap();
        crate::migrate(pool).await.unwrap();
    }

    pub async fn wait_for_a_row_lock_wait(pool: &PgPool) {
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM pg_stat_activity
                       WHERE datname = current_database() AND wait_event_type = 'Lock')",
                )
                .fetch_one(pool)
                .await
                .unwrap();
                if waiting {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
    }

    pub async fn outbox_types(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY event_type")
            .fetch_all(pool)
            .await
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use chrono::{DateTime, Utc};
    use shared_kernel::events::{ActionPerformed, MemberAdded};
    use shared_kernel::value_objects::{
        Address, AddressFields, CompanyKind, Document, PartnerType,
    };
    use shared_kernel::{PageRequest, RepositoryError};
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::testing::{migrate, outbox_types};
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::partner_repository::PartnerRepository;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, catalog, company_owned_by, confirmed_user, owner_of, partner,
        permissions, unconfirmed_user,
    };
    use crate::application::usecases::member::register::{
        RegisterMemberRequest, RegisterMemberUseCase,
    };
    use crate::enterprise::entities::company::{Company, CompanyRecord};
    use crate::enterprise::entities::partner::{Partner, PartnerRecord};
    use crate::enterprise::value_objects::member::role::Role;
    use crate::enterprise::value_objects::partner::state_registration::StateRegistration;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::member_repository::PgMemberRepository;
    use crate::infra::database::partner_repository::PgPartnerRepository;
    use crate::infra::database::queries::{
        find_membership, find_partner_details, find_partner_documents,
    };
    use crate::infra::database::user_repository::PgUserRepository;

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.test", "test", id)
    }

    async fn register_users(pool: &PgPool, users: &[&crate::enterprise::entities::user::User]) {
        let repository = PgUserRepository::new(pool.clone());
        for user in users {
            repository
                .register(user, &action(user.id()), &[])
                .await
                .unwrap();
        }
    }

    async fn insert_error(pool: &PgPool, sql: &'static str, ids: &[Uuid]) -> String {
        let mut query = sqlx::query(sql);
        for id in ids {
            query = query.bind(id);
        }
        query.execute(pool).await.unwrap_err().to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_rejects_values_outside_the_enums(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        register_users(&pool, &[&owner]).await;
        let company = company_owned_by(owner.id());
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();

        let kind = insert_error(
            &pool,
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES (gen_random_uuid(), 'X', '11144477735', 'mine', 1, now())",
            &[],
        )
        .await;
        let role = insert_error(
            &pool,
            "INSERT INTO party.members (id, company_id, user_id, role, created_at)
             VALUES (gen_random_uuid(), $1, $2, 'admin', now())",
            &[company.id(), owner.id()],
        )
        .await;
        let no_types = insert_error(
            &pool,
            "INSERT INTO party.partners (id, company_id, name, normalized_name, phone, document, types, created_at)
             VALUES (gen_random_uuid(), $1, 'X', 'x', '+5514999999999', '52998224725', '{}', now())",
            &[company.id()],
        )
        .await;
        let unknown_type = insert_error(
            &pool,
            "INSERT INTO party.partners (id, company_id, name, normalized_name, phone, document, types, created_at)
             VALUES (gen_random_uuid(), $1, 'X', 'x', '+5514999999999', '52998224725', '{landlord}', now())",
            &[company.id()],
        )
        .await;

        assert!(kind.contains("companies_kind_check"), "{kind}");
        assert!(role.contains("members_role_check"), "{role}");
        assert!(no_types.contains("partners_types_check"), "{no_types}");
        assert!(
            unknown_type.contains("partners_types_check"),
            "{unknown_type}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_keeps_the_references_inside_the_module(pool: PgPool) {
        migrate(&pool).await;

        let member = insert_error(
            &pool,
            "INSERT INTO party.members (id, company_id, user_id, role, created_at)
             VALUES (gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), 'owner', now())",
            &[],
        )
        .await;
        let address = insert_error(
            &pool,
            "INSERT INTO party.partner_addresses (partner_id, street, number, district, city, city_code, state, zip)
             VALUES (gen_random_uuid(), 'R', '1', 'C', 'B', '3506003', 'SP', '17010000')",
            &[],
        )
        .await;
        let permission = insert_error(
            &pool,
            "INSERT INTO party.member_permissions (member_id, permission)
             VALUES (gen_random_uuid(), 'partner:read')",
            &[],
        )
        .await;

        assert!(member.contains("foreign key"), "{member}");
        assert!(address.contains("foreign key"), "{address}");
        assert!(permission.contains("foreign key"), "{permission}");
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_partner_row_cascades_to_its_address(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        register_users(&pool, &[&owner]).await;
        let company = company_owned_by(owner.id());
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_address(Some(
            Address::new(AddressFields {
                street: "Rua".to_string(),
                number: "1".to_string(),
                complement: None,
                district: "Centro".to_string(),
                city: "Bauru".to_string(),
                city_code: "3506003".to_string(),
                state: "SP".to_string(),
                zip: "17010000".to_string(),
            })
            .unwrap(),
        ));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();

        sqlx::query("DELETE FROM party.partner_documents WHERE partner_id = $1")
            .bind(stored.id())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM party.partners WHERE id = $1")
            .bind(stored.id())
            .execute(&pool)
            .await
            .unwrap();

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM party.partner_addresses")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_contacts_of_users_are_unique_only_among_users_not_removed(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let mut first = ana();
        register_users(&pool, &[&first]).await;
        let same_phone = unconfirmed_user(
            "Outra",
            "outra@example.com",
            "+5514999999999",
            "11144477735",
        );
        let same_document = confirmed_user(
            "Outra",
            "outra@example.com",
            "+5514911111111",
            "52998224725",
        );

        for twin in [&same_phone, &same_document] {
            assert!(matches!(
                repository.register(twin, &action(twin.id()), &[]).await,
                Err(RepositoryError::Conflict(_))
            ));
        }

        first.remove();
        repository
            .remove(&first, &[], &action(first.id()), &[])
            .await
            .unwrap();
        assert!(
            repository
                .register(&same_phone, &action(same_phone.id()), &[])
                .await
                .is_ok()
        );
        assert!(
            repository
                .find_by_contact(&crate::enterprise::value_objects::contact::Contact::Email(
                    first.email().unwrap().clone()
                ))
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_failed_write_leaves_nothing_in_the_outbox(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        register_users(&pool, &[&owner]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let company = company_owned_by(owner.id());
        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let before = outbox_types(&pool).await;
        let mut stale = company.clone();
        stale.rename("Outro nome").unwrap();
        let mut current = repository.find_by_id(company.id()).await.unwrap().unwrap();
        current.rename("Nome atual").unwrap();
        repository
            .save(&current, &action(company.id()), &[])
            .await
            .unwrap();
        let after_first = outbox_types(&pool).await.len();

        let result = repository
            .save(
                &stale,
                &action(company.id()),
                &[shared_kernel::events::EventEnvelope::new(
                    &anonymous(),
                    &MemberAdded {
                        company_id: company.id(),
                        company_name: "x".to_string(),
                        user_id: owner.id(),
                    },
                )],
            )
            .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert_eq!(before.len() + 1, after_first);
        assert_eq!(outbox_types(&pool).await.len(), after_first);
    }

    #[sqlx::test(migrations = false)]
    async fn two_concurrent_saves_of_the_same_version_let_exactly_one_win(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        register_users(&pool, &[&owner]).await;
        let repository = Arc::new(PgCompanyRepository::new(pool.clone()));
        let company = company_owned_by(owner.id());
        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let company_id = company.id();
        let mut first = repository.find_by_id(company_id).await.unwrap().unwrap();
        let mut second = first.clone();
        first.rename("Primeira").unwrap();
        second.rename("Segunda").unwrap();

        let (a, b) = tokio::join!(
            {
                let repository = repository.clone();
                async move { repository.save(&first, &action(company_id), &[]).await }
            },
            {
                let repository = repository.clone();
                async move { repository.save(&second, &action(company_id), &[]).await }
            }
        );

        let outcomes = [a.is_ok(), b.is_ok()];
        assert_eq!(outcomes.iter().filter(|ok| **ok).count(), 1, "{outcomes:?}");
        assert!(
            [&a, &b]
                .iter()
                .any(|result| matches!(result, Err(RepositoryError::Conflict(_))))
        );
        let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert_eq!(stored.version(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn adding_the_same_person_at_the_same_time_creates_one_member_and_one_event(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        register_users(&pool, &[&owner, &ana]).await;
        let companies: Arc<dyn CompanyRepository> =
            Arc::new(PgCompanyRepository::new(pool.clone()));
        let users: Arc<dyn UserRepository> = Arc::new(PgUserRepository::new(pool.clone()));
        let company = company_owned_by(owner.id());
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let usecase = Arc::new(RegisterMemberUseCase::new(users, companies, catalog()));
        let actor = owner_of(&company, owner.id());
        let request = || RegisterMemberRequest {
            contact: "ana@example.com".to_string(),
            role: Role::Restricted,
            permissions: vec!["ticket:read".to_string()],
        };

        let (a, b) = tokio::join!(
            usecase.handle(&actor, request()),
            usecase.handle(&actor, request())
        );

        assert_eq!([a.is_ok(), b.is_ok()].iter().filter(|ok| **ok).count(), 1);
        let active: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.members WHERE company_id = $1 AND user_id = $2 AND deleted_at IS NULL",
        )
        .bind(company.id())
        .bind(ana.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(active, 1);
        let added = outbox_types(&pool)
            .await
            .into_iter()
            .filter(|kind| kind == "MemberAdded")
            .count();
        assert_eq!(added, 1);
    }

    fn at(partner: &Partner, created_at: DateTime<Utc>, name: &str, document: &str) -> Partner {
        Partner::restore(PartnerRecord {
            id: Uuid::now_v7(),
            company_id: partner.company_id(),
            name: name.to_string(),
            phones: partner.phones().clone(),
            document: Some(Document::new(document).unwrap()),
            several_cnpjs: false,
            person_kind: None,
            types: vec![PartnerType::Producer],
            state_registration: None,
            address: None,
            created_at,
            deleted_at: None,
        })
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn partners_created_at_the_same_instant_page_without_repeating_or_losing_rows(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let owner = bruno();
        register_users(&pool, &[&owner]).await;
        let company = company_owned_by(owner.id());
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let repository = PgPartnerRepository::new(pool);
        let base = partner(company.id(), "Base", "52998224725");
        let instant = Utc::now();
        let documents = ["52998224725", "11144477735", "12345678909", "39053344705"];
        for (index, document) in documents.iter().enumerate() {
            let one = at(&base, instant, &format!("Parceiro {index}"), document);
            repository.register(&one, &action(one.id())).await.unwrap();
        }

        let mut seen = Vec::new();
        for page in 1..=2 {
            let page = repository
                .list(
                    company.id(),
                    &Default::default(),
                    &PageRequest::new(Some(page), Some(2)).unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(page.total, 4);
            seen.extend(page.items.iter().map(Partner::id));
        }

        let mut sorted = seen.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 4);
        let mut descending = seen.clone();
        descending.sort_by(|a, b| b.cmp(a));
        assert_eq!(seen, descending);
    }

    #[sqlx::test(migrations = false)]
    async fn companies_and_members_created_at_the_same_instant_keep_a_stable_order(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        register_users(&pool, &[&owner, &ana]).await;
        let companies = PgCompanyRepository::new(pool.clone());
        let instant = Utc::now();
        let mut ids = Vec::new();
        for (index, document) in ["11222333000181", "11444777000161", "12ABC34501DE35"]
            .iter()
            .enumerate()
        {
            let source = Company::new(
                &format!("Companhia {index}"),
                Document::new(document).unwrap(),
                CompanyKind::Farm,
                ana.id(),
            )
            .unwrap();
            let same_instant = Company::restore(CompanyRecord {
                id: source.id(),
                name: source.name().to_string(),
                document: source.document().clone(),
                kind: source.kind(),
                assistant_enabled: false,
                version: 1,
                created_at: instant,
                deleted_at: None,
                members: source.members().to_vec(),
                purge_request: None,
            })
            .unwrap();
            companies
                .register(&same_instant, &action(same_instant.id()))
                .await
                .unwrap();
            ids.push(same_instant.id());
        }

        let mut seen = Vec::new();
        for page in 1..=3 {
            let page = companies
                .list_by_member(ana.id(), &PageRequest::new(Some(page), Some(1)).unwrap())
                .await
                .unwrap();
            assert_eq!(page.total, 3);
            seen.extend(page.items.iter().map(Company::id));
        }

        ids.sort_by(|a, b| b.cmp(a));
        assert_eq!(seen, ids);
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_page_is_stable_and_counts_only_active_members(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        register_users(&pool, &[&owner, &ana]).await;
        let companies = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        let ana_member = company
            .add_member(ana.id(), Role::Restricted, permissions(&["ticket:read"]))
            .unwrap()
            .id();
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let mut loaded = companies.find_by_id(company.id()).await.unwrap().unwrap();
        loaded.remove_member(ana_member).unwrap();
        companies
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();
        let members = PgMemberRepository::new(pool);

        let page =
            crate::application::repositories::traits::member_repository::MemberRepository::list(
                &members,
                company.id(),
                &PageRequest::new(Some(1), Some(1)).unwrap(),
            )
            .await
            .unwrap();
        let removed = crate::application::repositories::traits::member_repository::MemberRepository::find_by_id(
            &members,
            company.id(),
            ana_member,
        )
        .await
        .unwrap();

        assert_eq!(page.total, 1);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].member.user_id(), owner.id());
        assert!(removed.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn the_membership_query_ignores_a_removed_member(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        register_users(&pool, &[&owner, &ana]).await;
        let companies = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        let ana_member = company
            .add_member(ana.id(), Role::Restricted, permissions(&["ticket:read"]))
            .unwrap()
            .id();
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        assert!(
            find_membership(&pool, company.id(), ana.id())
                .await
                .unwrap()
                .is_some()
        );
        let mut loaded = companies.find_by_id(company.id()).await.unwrap().unwrap();
        loaded.remove_member(ana_member).unwrap();
        companies
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();

        assert_eq!(
            find_membership(&pool, company.id(), ana.id())
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_partner_details_carry_the_state_registration_and_the_address(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        register_users(&pool, &[&owner]).await;
        let company = company_owned_by(owner.id());
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        let address = Address::new(AddressFields {
            street: "Rua das Flores".to_string(),
            number: "100".to_string(),
            complement: Some("Sala 2".to_string()),
            district: "Centro".to_string(),
            city: "Bauru".to_string(),
            city_code: "3506003".to_string(),
            state: "SP".to_string(),
            zip: "17010-000".to_string(),
        })
        .unwrap();
        stored.change_address(Some(address.clone()));
        stored.change_state_registration(Some(StateRegistration::new("110.042.490.114").unwrap()));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();

        let details = find_partner_details(&pool, company.id(), &[stored.id()])
            .await
            .unwrap();

        assert_eq!(details.len(), 1);
        assert_eq!(
            details[0].state_registration.as_deref(),
            Some("110042490114")
        );
        assert_eq!(details[0].address, Some(address));
        assert_eq!(details[0].document.as_ref(), stored.document());
    }

    #[sqlx::test(migrations = false)]
    async fn the_partner_documents_are_of_the_company_and_a_bad_one_is_none(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        register_users(&pool, &[&owner]).await;
        let companies = PgCompanyRepository::new(pool.clone());
        let company = company_owned_by(owner.id());
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let other = Company::new(
            "Armazém Vizinho",
            Document::new("11444777000161").unwrap(),
            CompanyKind::GrainMerchant,
            owner.id(),
        )
        .unwrap();
        companies
            .register(&other, &action(other.id()))
            .await
            .unwrap();
        let repository = PgPartnerRepository::new(pool.clone());
        let good = partner(company.id(), "João", "52998224725");
        let bad = partner(company.id(), "Maria", "39053344705");
        let theirs = partner(other.id(), "Pedro", "11144477735");
        for stored in [&good, &bad, &theirs] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }
        sqlx::query("UPDATE party.partners SET document = '123' WHERE id = $1")
            .bind(bad.id())
            .execute(&pool)
            .await
            .unwrap();

        let mut found = find_partner_documents(
            &pool,
            company.id(),
            &[good.id(), bad.id(), theirs.id(), Uuid::now_v7()],
        )
        .await
        .unwrap();
        found.sort_by(|a, b| a.name.cmp(&b.name));

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "João");
        assert_eq!(found[0].document.as_ref(), good.document());
        assert_eq!(found[1].name, "Maria");
        assert_eq!(found[1].document, None);
        assert!(
            find_partner_documents(&pool, company.id(), &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_user_with_a_removed_and_an_active_membership_deletes_both_rows(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        register_users(&pool, &[&owner, &ana]).await;
        let users = PgUserRepository::new(pool.clone());
        let companies = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        let first = company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(first).unwrap();
        company
            .add_member(ana.id(), Role::Restricted, permissions(&["ticket:read"]))
            .unwrap();
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let mut loaded = companies.list_with_user(ana.id()).await.unwrap();
        loaded[0].purge_members_of(ana.id()).unwrap();

        users
            .purge(&ana, &loaded, &action(ana.id()), &[])
            .await
            .unwrap();

        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM party.members WHERE user_id = $1")
            .bind(ana.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        let permissions_left: i64 =
            sqlx::query_scalar("SELECT count(*) FROM party.member_permissions")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(rows, 0);
        assert_eq!(permissions_left, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_user_blocked_in_one_company_changes_no_row(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        register_users(&pool, &[&owner, &ana]).await;
        let users = PgUserRepository::new(pool.clone());
        let companies = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let mut stale = companies.find_by_id(company.id()).await.unwrap().unwrap();
        stale.remove_member_of(ana.id()).unwrap();
        let mut fresh = companies.find_by_id(company.id()).await.unwrap().unwrap();
        fresh.rename("Mudou").unwrap();
        companies
            .save(&fresh, &action(company.id()), &[])
            .await
            .unwrap();
        let mut gone = ana.clone();
        gone.remove();

        let result = users.remove(&gone, &[stale], &action(ana.id()), &[]).await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert!(users.find_by_id(ana.id()).await.unwrap().is_some());
        let reloaded = companies.find_by_id(company.id()).await.unwrap().unwrap();
        assert!(reloaded.active_member_of(ana.id()).is_some());
    }
}
