use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::{CompanyKind, Document, Permission};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{corrupt, stored_permission};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::{Company, CompanyRecord};
use crate::enterprise::entities::member::{Member, MemberRecord};

macro_rules! select_companies {
    () => {
        "SELECT c.id, c.name, c.document, c.kind, c.version, c.created_at, c.deleted_at FROM party.companies c"
    };
}

macro_rules! select_members {
    () => {
        "SELECT m.id, m.company_id, m.user_id, m.role,
                ARRAY(SELECT p.permission FROM party.member_permissions p
                      WHERE p.member_id = m.id ORDER BY p.permission) AS permissions,
                m.created_at, m.deleted_at
         FROM party.members m"
    };
}

#[derive(sqlx::FromRow)]
struct CompanyRow {
    id: Uuid,
    name: String,
    document: String,
    kind: String,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
pub(super) struct MemberRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
    pub permissions: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl MemberRow {
    pub(super) fn into_member(self) -> Result<Member, RepositoryError> {
        Member::restore(MemberRecord {
            id: self.id,
            company_id: self.company_id,
            user_id: self.user_id,
            role: self.role.parse().map_err(corrupt)?,
            permissions: self
                .permissions
                .iter()
                .map(|value| stored_permission(value))
                .collect::<Result<_, _>>()
                .map_err(corrupt)?,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgCompanyRepository {
    pool: PgPool,
}

impl PgCompanyRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn assemble(&self, rows: Vec<CompanyRow>) -> Result<Vec<Company>, RepositoryError> {
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut members: HashMap<Uuid, Vec<Member>> = HashMap::new();
        let member_rows = sqlx::query_as::<_, MemberRow>(concat!(
            select_members!(),
            " WHERE m.company_id = ANY($1) ORDER BY m.created_at, m.id"
        ))
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;
        for row in member_rows {
            members
                .entry(row.company_id)
                .or_default()
                .push(row.into_member()?);
        }

        rows.into_iter()
            .map(|row| {
                Company::restore(CompanyRecord {
                    members: members.remove(&row.id).unwrap_or_default(),
                    id: row.id,
                    name: row.name,
                    document: Document::new(&row.document).map_err(corrupt)?,
                    kind: row.kind.parse::<CompanyKind>().map_err(corrupt)?,
                    version: row.version,
                    created_at: row.created_at,
                    deleted_at: row.deleted_at,
                })
                .map_err(corrupt)
            })
            .collect()
    }
}

pub(super) async fn write_companies(
    conn: &mut PgConnection,
    companies: &[Company],
) -> Result<(), RepositoryError> {
    if companies.is_empty() {
        return Ok(());
    }

    let ids: Vec<Uuid> = companies.iter().map(Company::id).collect();
    let names: Vec<&str> = companies.iter().map(Company::name).collect();
    let deleted_at: Vec<Option<DateTime<Utc>>> =
        companies.iter().map(Company::deleted_at).collect();
    let versions: Vec<i64> = companies.iter().map(Company::version).collect();

    let updated = sqlx::query(
        "UPDATE party.companies AS c
         SET name = v.name, deleted_at = v.deleted_at, version = c.version + 1
         FROM UNNEST($1::uuid[], $2::text[], $3::timestamptz[], $4::bigint[])
              AS v(id, name, deleted_at, version)
         WHERE c.id = v.id AND c.version = v.version",
    )
    .bind(&ids)
    .bind(&names)
    .bind(&deleted_at)
    .bind(&versions)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != companies.len() as u64 {
        return Err(RepositoryError::Conflict(
            "party.companies.version".to_string(),
        ));
    }

    let members: Vec<&Member> = companies
        .iter()
        .flat_map(|company| company.members())
        .collect();
    let member_ids: Vec<Uuid> = members.iter().map(|member| member.id()).collect();
    sqlx::query("DELETE FROM party.members WHERE company_id = ANY($1) AND NOT (id = ANY($2))")
        .bind(&ids)
        .bind(&member_ids)
        .execute(&mut *conn)
        .await?;

    write_members(conn, &members).await
}

async fn write_members(
    conn: &mut PgConnection,
    members: &[&Member],
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = members.iter().map(|member| member.id()).collect();
    let company_ids: Vec<Uuid> = members.iter().map(|member| member.company_id()).collect();
    let user_ids: Vec<Uuid> = members.iter().map(|member| member.user_id()).collect();
    let roles: Vec<&str> = members
        .iter()
        .map(|member| member.role().as_str())
        .collect();
    let created_at: Vec<DateTime<Utc>> = members.iter().map(|member| member.created_at()).collect();
    let deleted_at: Vec<Option<DateTime<Utc>>> =
        members.iter().map(|member| member.deleted_at()).collect();

    sqlx::query(
        "INSERT INTO party.members (id, company_id, user_id, role, created_at, deleted_at)
         SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::uuid[], $4::text[], $5::timestamptz[], $6::timestamptz[])
         ON CONFLICT (id) DO UPDATE SET role = EXCLUDED.role, deleted_at = EXCLUDED.deleted_at",
    )
    .bind(&ids)
    .bind(&company_ids)
    .bind(&user_ids)
    .bind(&roles)
    .bind(&created_at)
    .bind(&deleted_at)
    .execute(&mut *conn)
    .await?;

    let (permission_members, permissions): (Vec<Uuid>, Vec<&str>) = members
        .iter()
        .flat_map(|member| {
            member
                .permissions()
                .iter()
                .map(move |permission| (member.id(), Permission::as_str(permission)))
        })
        .unzip();

    sqlx::query("DELETE FROM party.member_permissions WHERE member_id = ANY($1)")
        .bind(&ids)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO party.member_permissions (member_id, permission)
         SELECT * FROM UNNEST($1::uuid[], $2::text[])",
    )
    .bind(&permission_members)
    .bind(&permissions)
    .execute(&mut *conn)
    .await?;

    Ok(())
}

#[async_trait]
impl CompanyRepository for PgCompanyRepository {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<Company>, RepositoryError> {
        let rows = sqlx::query_as::<_, CompanyRow>(concat!(
            select_companies!(),
            " WHERE c.id = $1 AND c.deleted_at IS NULL"
        ))
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(self.assemble(rows).await?.pop())
    }

    async fn list_by_member(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError> {
        let rows = sqlx::query_as::<_, CompanyRow>(concat!(
            select_companies!(),
            " WHERE c.deleted_at IS NULL AND EXISTS (
                SELECT 1 FROM party.members m
                WHERE m.company_id = c.id AND m.user_id = $1 AND m.deleted_at IS NULL)
              ORDER BY c.created_at DESC, c.id DESC LIMIT $2 OFFSET $3"
        ))
        .bind(user_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;

        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.companies c
             WHERE c.deleted_at IS NULL AND EXISTS (
                SELECT 1 FROM party.members m
                WHERE m.company_id = c.id AND m.user_id = $1 AND m.deleted_at IS NULL)",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page {
            items: self.assemble(rows).await?,
            total,
        })
    }

    async fn list_with_user(&self, user_id: Uuid) -> Result<Vec<Company>, RepositoryError> {
        let rows = sqlx::query_as::<_, CompanyRow>(concat!(
            select_companies!(),
            " WHERE EXISTS (SELECT 1 FROM party.members m WHERE m.company_id = c.id AND m.user_id = $1)
              ORDER BY c.created_at, c.id"
        ))
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        self.assemble(rows).await
    }

    async fn document_taken(&self, document: &Document) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM party.companies WHERE document = $1 AND deleted_at IS NULL)",
        )
        .bind(document.as_str())
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        company: &Company,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(company.id())
        .bind(company.name())
        .bind(company.document().as_str())
        .bind(company.kind().as_str())
        .bind(company.version())
        .bind(company.created_at())
        .bind(company.deleted_at())
        .execute(&mut *tx)
        .await?;
        let members: Vec<&Member> = company.members().iter().collect();
        write_members(&mut tx, &members).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        write_companies(&mut tx, std::slice::from_ref(company)).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::events::CompanyRemoved;

    use super::*;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, company_owned_by, permissions,
    };
    use crate::enterprise::entities::user::User;
    use crate::enterprise::value_objects::member::role::Role;
    use crate::infra::database::testing::{migrate, outbox_types};
    use crate::infra::database::user_repository::PgUserRepository;

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.company.test", "company", id)
    }

    async fn users(pool: &PgPool, users: &[&User]) {
        let repository = PgUserRepository::new(pool.clone());
        for user in users {
            repository
                .register(user, &action(user.id()), &[])
                .await
                .unwrap();
        }
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_loads_the_company_with_its_members(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool);
        let mut company = company_owned_by(owner.id());
        company
            .add_member(
                ana.id(),
                Role::Restricted,
                permissions(&["partner:read", "ticket:read"]),
            )
            .unwrap();

        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();

        let loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert_eq!(loaded.name(), company.name());
        assert_eq!(loaded.document(), company.document());
        assert_eq!(loaded.kind(), company.kind());
        assert_eq!(loaded.version(), 1);
        let member = loaded.active_member_of(ana.id()).unwrap();
        assert_eq!(member.role(), Role::Restricted);
        assert_eq!(
            member.permissions(),
            &permissions(&["partner:read", "ticket:read"])
        );
        assert!(loaded.active_member_of(owner.id()).unwrap().is_owner());
    }

    #[sqlx::test(migrations = false)]
    async fn save_bumps_the_version_and_writes_member_changes(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        let member_id = company
            .add_member(ana.id(), Role::Restricted, permissions(&["partner:read"]))
            .unwrap()
            .id();
        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        loaded
            .change_member_access(member_id, Role::Restricted, permissions(&["ticket:read"]))
            .unwrap();
        loaded.rename("Nova Safra").unwrap();
        let event = EventEnvelope::new(
            &anonymous(),
            &CompanyRemoved {
                company_id: company.id(),
            },
        );

        repository
            .save(&loaded, &action(company.id()), &[event])
            .await
            .unwrap();

        let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert_eq!(stored.version(), 2);
        assert_eq!(stored.name(), "Nova Safra");
        assert_eq!(
            stored.active_member(member_id).unwrap().permissions(),
            &permissions(&["ticket:read"])
        );
        assert_eq!(
            outbox_types(&pool).await,
            [
                "ActionPerformed",
                "ActionPerformed",
                "ActionPerformed",
                "ActionPerformed",
                "CompanyRemoved"
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_stale_version_is_a_conflict_and_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        users(&pool, &[&owner]).await;
        let repository = PgCompanyRepository::new(pool);
        let company = company_owned_by(owner.id());
        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let mut first = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let mut second = first.clone();
        first.rename("Primeira").unwrap();
        second.rename("Segunda").unwrap();
        repository
            .save(&first, &action(company.id()), &[])
            .await
            .unwrap();

        assert!(matches!(
            repository.save(&second, &action(company.id()), &[]).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(
            repository
                .find_by_id(company.id())
                .await
                .unwrap()
                .unwrap()
                .name(),
            "Primeira"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn save_deletes_a_purged_member_and_its_permissions(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        let member_id = company
            .add_member(ana.id(), Role::Restricted, permissions(&["partner:read"]))
            .unwrap()
            .id();
        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        loaded.purge_member(member_id).unwrap();

        repository
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();

        let permissions_left: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.member_permissions WHERE member_id = $1",
        )
        .bind(member_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(permissions_left, 0);
        let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert!(stored.member(member_id).is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_users_active_companies_newest_first(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool);
        let first = company_owned_by(ana.id());
        let mut second = Company::new(
            "Fazenda",
            Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            owner.id(),
        )
        .unwrap();
        second
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        let mut removed = Company::new(
            "Removida",
            Document::new("52998224725").unwrap(),
            CompanyKind::Farm,
            ana.id(),
        )
        .unwrap();
        for company in [&first, &second, &removed] {
            repository
                .register(company, &action(company.id()))
                .await
                .unwrap();
        }
        removed.remove();
        repository
            .save(&removed, &action(removed.id()), &[])
            .await
            .unwrap();

        let page = repository
            .list_by_member(ana.id(), &PageRequest::new(Some(1), Some(1)).unwrap())
            .await
            .unwrap();
        let all_rows = repository.list_with_user(ana.id()).await.unwrap();

        assert_eq!(page.total, 2);
        assert_eq!(
            page.items.iter().map(Company::id).collect::<Vec<_>>(),
            [second.id()]
        );
        assert_eq!(all_rows.len(), 3);
    }

    #[sqlx::test(migrations = false)]
    async fn the_document_is_unique_among_active_companies(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        users(&pool, &[&owner]).await;
        let repository = PgCompanyRepository::new(pool);
        let mut company = company_owned_by(owner.id());
        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let twin = company_owned_by(owner.id());

        assert!(repository.document_taken(company.document()).await.unwrap());
        assert!(matches!(
            repository.register(&twin, &action(twin.id())).await,
            Err(RepositoryError::Conflict(_))
        ));

        company.remove();
        repository
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();
        assert!(!repository.document_taken(company.document()).await.unwrap());
        assert!(repository.register(&twin, &action(twin.id())).await.is_ok());
    }
}
