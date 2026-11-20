use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::{Document, Permission};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::application::queries::{corrupt, repository_error};
use crate::application::repositories::CompanyRepository;
use crate::enterprise::entities::{Company, Member};

#[derive(FromRow)]
struct CompanyRow {
    id: Uuid,
    name: String,
    document: String,
    kind: String,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
pub(super) struct MemberRow {
    pub(super) id: Uuid,
    pub(super) company_id: Uuid,
    pub(super) user_id: Uuid,
    pub(super) role: String,
    pub(super) permissions: Vec<String>,
    pub(super) created_at: DateTime<Utc>,
    pub(super) deleted_at: Option<DateTime<Utc>>,
}

impl MemberRow {
    pub(super) fn into_member(self, catalog: &[&str]) -> Result<Member, RepositoryError> {
        let permissions = self
            .permissions
            .iter()
            .map(|value| Permission::new(value, catalog).map_err(corrupt))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Member::restore(
            self.id,
            self.company_id,
            self.user_id,
            self.role.parse().map_err(corrupt)?,
            permissions,
            self.created_at,
            self.deleted_at,
        ))
    }
}

const EXISTS_DOCUMENT: &str =
    "SELECT EXISTS (SELECT 1 FROM party.companies WHERE document = $1 AND deleted_at IS NULL)";

const FIND_BY_ID: &str = "
SELECT c.id, c.name, c.document, c.kind, c.version, c.created_at, c.deleted_at
FROM party.companies c
WHERE c.id = $1 AND c.deleted_at IS NULL";

const FIND_BY_USER: &str = "
SELECT c.id, c.name, c.document, c.kind, c.version, c.created_at, c.deleted_at
FROM party.companies c
WHERE EXISTS (SELECT 1 FROM party.members m WHERE m.company_id = c.id AND m.user_id = $1)
ORDER BY c.created_at, c.id";

const LIST_BY_MEMBER: &str = "
SELECT c.id, c.name, c.document, c.kind, c.version, c.created_at, c.deleted_at
FROM party.companies c
WHERE c.deleted_at IS NULL
  AND EXISTS (SELECT 1 FROM party.members m WHERE m.company_id = c.id AND m.user_id = $1 AND m.deleted_at IS NULL)
ORDER BY c.created_at DESC, c.id DESC
LIMIT $2 OFFSET $3";

const COUNT_BY_MEMBER: &str = "
SELECT count(*)
FROM party.companies c
WHERE c.deleted_at IS NULL
  AND EXISTS (SELECT 1 FROM party.members m WHERE m.company_id = c.id AND m.user_id = $1 AND m.deleted_at IS NULL)";

const MEMBERS_OF: &str = "
SELECT m.id, m.company_id, m.user_id, m.role, m.created_at, m.deleted_at,
       COALESCE(array_agg(p.permission ORDER BY p.permission) FILTER (WHERE p.permission IS NOT NULL), ARRAY[]::TEXT[]) AS permissions
FROM party.members m
LEFT JOIN party.member_permissions p ON p.member_id = m.id
WHERE m.company_id = ANY($1)
GROUP BY m.id
ORDER BY m.created_at, m.id";

const INSERT_COMPANY: &str = "
INSERT INTO party.companies (id, name, document, kind, version, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7)";

const UPDATE_COMPANY: &str = "
UPDATE party.companies SET name = $2, deleted_at = $3, version = version + 1
WHERE id = $1 AND version = $4";

const DELETE_MISSING_MEMBERS: &str = "
DELETE FROM party.members WHERE company_id = $1 AND NOT (id = ANY($2))";

const UPSERT_MEMBERS: &str = "
INSERT INTO party.members (id, company_id, user_id, role, created_at, deleted_at)
SELECT * FROM UNNEST($1::UUID[], $2::UUID[], $3::UUID[], $4::TEXT[], $5::TIMESTAMPTZ[], $6::TIMESTAMPTZ[])
ON CONFLICT (id) DO UPDATE SET role = EXCLUDED.role, deleted_at = EXCLUDED.deleted_at";

const DELETE_PERMISSIONS: &str = "DELETE FROM party.member_permissions WHERE member_id = ANY($1)";

const INSERT_PERMISSIONS: &str = "
INSERT INTO party.member_permissions (member_id, permission)
SELECT * FROM UNNEST($1::UUID[], $2::TEXT[])";

pub(crate) struct PgCompanyRepository {
    pool: PgPool,
    catalog: Arc<[&'static str]>,
}

impl PgCompanyRepository {
    pub(crate) fn new(pool: PgPool, catalog: Arc<[&'static str]>) -> Self {
        Self { pool, catalog }
    }

    async fn assemble(&self, rows: Vec<CompanyRow>) -> Result<Vec<Company>, RepositoryError> {
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let member_rows = sqlx::query_as::<_, MemberRow>(MEMBERS_OF)
            .bind(&ids)
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;
        let mut members: HashMap<Uuid, Vec<Member>> = HashMap::new();
        for row in member_rows {
            let company_id = row.company_id;
            members
                .entry(company_id)
                .or_default()
                .push(row.into_member(&self.catalog)?);
        }
        rows.into_iter()
            .map(|row| {
                Company::restore(
                    row.id,
                    row.name,
                    Document::new(&row.document).map_err(corrupt)?,
                    row.kind.parse().map_err(corrupt)?,
                    row.version,
                    row.created_at,
                    row.deleted_at,
                    members.remove(&row.id).unwrap_or_default(),
                )
                .map_err(corrupt)
            })
            .collect()
    }
}

#[async_trait]
impl CompanyRepository for PgCompanyRepository {
    async fn exists_document(&self, document: &Document) -> Result<bool, RepositoryError> {
        sqlx::query_scalar(EXISTS_DOCUMENT)
            .bind(document.as_str())
            .fetch_one(&self.pool)
            .await
            .map_err(repository_error)
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<Company>, RepositoryError> {
        let rows = sqlx::query_as::<_, CompanyRow>(FIND_BY_ID)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(self.assemble(rows).await?.into_iter().next())
    }

    async fn find_by_user(&self, user_id: Uuid) -> Result<Vec<Company>, RepositoryError> {
        let rows = sqlx::query_as::<_, CompanyRow>(FIND_BY_USER)
            .bind(user_id)
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;
        self.assemble(rows).await
    }

    async fn list_by_member(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError> {
        let rows = sqlx::query_as::<_, CompanyRow>(LIST_BY_MEMBER)
            .bind(user_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;
        let total: i64 = sqlx::query_scalar(COUNT_BY_MEMBER)
            .bind(user_id)
            .fetch_one(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(Page {
            items: self.assemble(rows).await?,
            total,
        })
    }

    async fn register(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        sqlx::query(INSERT_COMPANY)
            .bind(company.id())
            .bind(company.name())
            .bind(company.document().as_str())
            .bind(company.kind().as_str())
            .bind(company.version())
            .bind(company.created_at())
            .bind(company.deleted_at())
            .execute(&mut *tx)
            .await
            .map_err(repository_error)?;
        save_members(&mut tx, company).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await.map_err(repository_error)
    }

    async fn save(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        save_company(&mut tx, company).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await.map_err(repository_error)
    }
}

pub(super) async fn save_company(
    conn: &mut PgConnection,
    company: &Company,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(UPDATE_COMPANY)
        .bind(company.id())
        .bind(company.name())
        .bind(company.deleted_at())
        .bind(company.version())
        .execute(&mut *conn)
        .await
        .map_err(repository_error)?
        .rows_affected();
    if updated == 0 {
        return Err(RepositoryError::Conflict("companies_version".into()));
    }
    save_members(conn, company).await
}

async fn save_members(conn: &mut PgConnection, company: &Company) -> Result<(), RepositoryError> {
    let members = company.members();
    let ids: Vec<Uuid> = members.iter().map(Member::id).collect();
    sqlx::query(DELETE_MISSING_MEMBERS)
        .bind(company.id())
        .bind(&ids)
        .execute(&mut *conn)
        .await
        .map_err(repository_error)?;
    sqlx::query(UPSERT_MEMBERS)
        .bind(&ids)
        .bind(members.iter().map(Member::company_id).collect::<Vec<_>>())
        .bind(members.iter().map(Member::user_id).collect::<Vec<_>>())
        .bind(
            members
                .iter()
                .map(|member| member.role().as_str())
                .collect::<Vec<_>>(),
        )
        .bind(members.iter().map(Member::created_at).collect::<Vec<_>>())
        .bind(members.iter().map(Member::deleted_at).collect::<Vec<_>>())
        .execute(&mut *conn)
        .await
        .map_err(repository_error)?;
    sqlx::query(DELETE_PERMISSIONS)
        .bind(&ids)
        .execute(&mut *conn)
        .await
        .map_err(repository_error)?;
    let (member_ids, permissions): (Vec<Uuid>, Vec<&str>) = members
        .iter()
        .flat_map(|member| {
            member
                .permissions()
                .iter()
                .map(move |permission| (member.id(), permission.as_str()))
        })
        .unzip();
    if !member_ids.is_empty() {
        sqlx::query(INSERT_PERMISSIONS)
            .bind(&member_ids)
            .bind(&permissions)
            .execute(&mut *conn)
            .await
            .map_err(repository_error)?;
    }
    Ok(())
}
