use async_trait::async_trait;
use shared_kernel::value_objects::Phone;
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_repository::MemberRow;
use super::{corrupt, stored_email};
use crate::application::repositories::traits::member_repository::{
    MemberDetails, MemberName, MemberRepository,
};

macro_rules! select_member_details {
    () => {
        "SELECT m.id, m.company_id, m.user_id, m.role,
                ARRAY(SELECT p.permission FROM party.member_permissions p
                      WHERE p.member_id = m.id ORDER BY p.permission) AS permissions,
                m.created_at, m.deleted_at, u.name, u.email, u.phone
         FROM party.members m
         JOIN party.users u ON u.id = m.user_id"
    };
}

#[derive(sqlx::FromRow)]
struct MemberDetailsRow {
    #[sqlx(flatten)]
    member: MemberRow,
    name: String,
    email: Option<String>,
    phone: String,
}

impl MemberDetailsRow {
    fn into_details(self) -> Result<MemberDetails, RepositoryError> {
        Ok(MemberDetails {
            member: self.member.into_member()?,
            name: self.name,
            email: stored_email(self.email.as_deref())?,
            phone: Phone::new(&self.phone).map_err(corrupt)?,
        })
    }
}

pub struct PgMemberRepository {
    pool: PgPool,
}

impl PgMemberRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl MemberRepository for PgMemberRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<MemberDetails>, RepositoryError> {
        sqlx::query_as::<_, MemberDetailsRow>(concat!(
            select_member_details!(),
            " WHERE m.company_id = $1 AND m.id = $2 AND m.deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(MemberDetailsRow::into_details)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<MemberDetails>, RepositoryError> {
        let items = sqlx::query_as::<_, MemberDetailsRow>(concat!(
            select_member_details!(),
            " WHERE m.company_id = $1 AND m.deleted_at IS NULL",
            " ORDER BY m.created_at DESC, m.id DESC LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(MemberDetailsRow::into_details)
        .collect::<Result<_, _>>()?;

        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.members WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn names(&self, company_id: Uuid) -> Result<Vec<MemberName>, RepositoryError> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT u.id, u.name
             FROM party.members m
             JOIN party.users u ON u.id = m.user_id
             WHERE m.company_id = $1 AND m.deleted_at IS NULL AND u.deleted_at IS NULL
             ORDER BY u.name, u.id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(user_id, name)| MemberName { user_id, name })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, company_owned_by, permissions,
    };
    use crate::enterprise::value_objects::member::role::Role;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::testing::migrate;
    use crate::infra::database::user_repository::PgUserRepository;

    #[sqlx::test(migrations = false)]
    async fn lists_and_gets_active_members_with_their_users_contacts(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        let users = PgUserRepository::new(pool.clone());
        let companies = PgCompanyRepository::new(pool.clone());
        for user in [&owner, &ana] {
            let action = ActionPerformed::new(&anonymous(), "test", "user", user.id());
            users.register(user, &action, &[]).await.unwrap();
        }
        let mut company = company_owned_by(owner.id());
        let member_id = company
            .add_member(ana.id(), Role::Restricted, permissions(&["ticket:read"]))
            .unwrap()
            .id();
        let action = ActionPerformed::new(&anonymous(), "test", "company", company.id());
        companies.register(&company, &action).await.unwrap();
        let other = company_owned_by(ana.id());
        let other = crate::enterprise::entities::company::Company::new(
            "Outra",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            other.kind(),
            ana.id(),
        )
        .unwrap();
        companies.register(&other, &action).await.unwrap();
        let repository = PgMemberRepository::new(pool);

        let page = repository
            .list(company.id(), &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();
        let found = repository
            .find_by_id(company.id(), member_id)
            .await
            .unwrap()
            .unwrap();
        let elsewhere = repository.find_by_id(other.id(), member_id).await.unwrap();

        assert_eq!(page.total, 2);
        assert_eq!(page.items[0].member.id(), member_id);
        assert_eq!(page.items[0].name, "Ana");
        assert_eq!(page.items[0].email.as_ref(), ana.email());
        assert_eq!(page.items[1].member.user_id(), owner.id());
        assert_eq!(found.phone, *ana.phone());
        assert_eq!(found.member.permissions(), &permissions(&["ticket:read"]));
        assert!(elsewhere.is_none());
    }
}
