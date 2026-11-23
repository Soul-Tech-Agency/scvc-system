use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::value_objects::{Email, Phone};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::company_repository::MemberRow;
use crate::application::queries::{NamedMembership, corrupt, find_named_membership};
use crate::application::repositories::{MemberDetails, MemberRepository};

#[derive(FromRow)]
struct MemberDetailsRow {
    id: Uuid,
    company_id: Uuid,
    user_id: Uuid,
    role: String,
    permissions: Vec<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    name: String,
    email: String,
    phone: String,
}

impl MemberDetailsRow {
    fn into_details(self, catalog: &[&str]) -> Result<MemberDetails, RepositoryError> {
        let email = Email::new(&self.email).map_err(corrupt)?;
        let phone = Phone::new(&self.phone).map_err(corrupt)?;
        let name = self.name;
        let member = MemberRow {
            id: self.id,
            company_id: self.company_id,
            user_id: self.user_id,
            role: self.role,
            permissions: self.permissions,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        }
        .into_member(catalog)?;
        Ok(MemberDetails {
            member,
            name,
            email,
            phone: Some(phone),
        })
    }
}

const FIND_BY_ID: &str = "
SELECT m.id, m.company_id, m.user_id, m.role, m.created_at, m.deleted_at,
       COALESCE(array_agg(p.permission ORDER BY p.permission) FILTER (WHERE p.permission IS NOT NULL), ARRAY[]::TEXT[]) AS permissions,
       u.name, u.email, u.phone
FROM party.members m
JOIN party.companies c ON c.id = m.company_id
JOIN party.users u ON u.id = m.user_id
LEFT JOIN party.member_permissions p ON p.member_id = m.id
WHERE m.company_id = $1 AND m.id = $2 AND c.deleted_at IS NULL
GROUP BY m.id, u.id";

const LIST: &str = "
SELECT m.id, m.company_id, m.user_id, m.role, m.created_at, m.deleted_at,
       COALESCE(array_agg(p.permission ORDER BY p.permission) FILTER (WHERE p.permission IS NOT NULL), ARRAY[]::TEXT[]) AS permissions,
       u.name, u.email, u.phone
FROM party.members m
JOIN party.companies c ON c.id = m.company_id
JOIN party.users u ON u.id = m.user_id
LEFT JOIN party.member_permissions p ON p.member_id = m.id
WHERE m.company_id = $1 AND m.deleted_at IS NULL AND c.deleted_at IS NULL
GROUP BY m.id, u.id
ORDER BY m.created_at DESC, m.id DESC
LIMIT $2 OFFSET $3";

const COUNT: &str = "
SELECT count(*)
FROM party.members m
JOIN party.companies c ON c.id = m.company_id
WHERE m.company_id = $1 AND m.deleted_at IS NULL AND c.deleted_at IS NULL";

pub(crate) struct PgMemberRepository {
    pool: PgPool,
    catalog: Arc<[&'static str]>,
}

impl PgMemberRepository {
    pub(crate) fn new(pool: PgPool, catalog: Arc<[&'static str]>) -> Self {
        Self { pool, catalog }
    }
}

#[async_trait]
impl MemberRepository for PgMemberRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<MemberDetails>, RepositoryError> {
        sqlx::query_as::<_, MemberDetailsRow>(FIND_BY_ID)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(|row| row.into_details(&self.catalog))
            .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<MemberDetails>, RepositoryError> {
        let rows = sqlx::query_as::<_, MemberDetailsRow>(LIST)
            .bind(company_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(|row| row.into_details(&self.catalog))
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn find_membership(
        &self,
        company_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<NamedMembership>, RepositoryError> {
        find_named_membership(&self.pool, company_id, user_id).await
    }
}
