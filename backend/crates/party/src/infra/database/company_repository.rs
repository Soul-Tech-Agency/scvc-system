use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Channel, CompanyKind, Document, Permission};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt, stored_permission};
use crate::application::repositories::traits::company_repository::{
    CompanyRepository, check_created,
};
use crate::enterprise::entities::company::{Company, CompanyRecord};
use crate::enterprise::entities::company_purge_request::{
    CompanyPurgeRequest, CompanyPurgeRequestRecord,
};
use crate::enterprise::entities::member::{Member, MemberRecord};

macro_rules! select_companies {
    () => {
        "SELECT c.id, c.name, c.document, c.kind, c.assistant_enabled, c.version, c.created_at, c.deleted_at FROM party.companies c"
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
    assistant_enabled: bool,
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

#[derive(sqlx::FromRow)]
struct PurgeRequestRow {
    id: Uuid,
    company_id: Uuid,
    requested_by: Uuid,
    requested_by_name: Option<String>,
    channel: String,
    status: String,
    purge_at: Option<DateTime<Utc>>,
    canceled_by: Option<Uuid>,
    owner_ids: Vec<Uuid>,
    created_at: DateTime<Utc>,
}

impl PurgeRequestRow {
    fn into_purge_request(self) -> Result<CompanyPurgeRequest, RepositoryError> {
        CompanyPurgeRequest::restore(CompanyPurgeRequestRecord {
            id: self.id,
            company_id: self.company_id,
            requested_by: self.requested_by,
            requested_by_name: self.requested_by_name,
            channel: self.channel.parse::<Channel>().map_err(corrupt)?,
            status: self.status.parse().map_err(corrupt)?,
            purge_at: self.purge_at,
            canceled_by: self.canceled_by,
            owner_ids: self.owner_ids,
            created_at: self.created_at,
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
        let mut purge_requests: HashMap<Uuid, CompanyPurgeRequest> = HashMap::new();
        let purge_rows = sqlx::query_as::<_, PurgeRequestRow>(
            "SELECT r.id, r.company_id, r.requested_by, u.name AS requested_by_name, r.channel,
                    r.status, r.purge_at, r.canceled_by, r.owner_ids, r.created_at
             FROM party.company_purge_requests r
             LEFT JOIN party.users u ON u.id = r.requested_by AND u.deleted_at IS NULL
             WHERE r.company_id = ANY($1)
               AND r.status IN ('awaiting_code', 'scheduled', 'exporting')",
        )
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;
        for row in purge_rows {
            purge_requests.insert(row.company_id, row.into_purge_request()?);
        }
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
                    purge_request: purge_requests.remove(&row.id),
                    id: row.id,
                    name: row.name,
                    document: Document::new(&row.document).map_err(corrupt)?,
                    kind: row.kind.parse::<CompanyKind>().map_err(corrupt)?,
                    assistant_enabled: row.assistant_enabled,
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
    let assistant_enabled: Vec<bool> = companies.iter().map(Company::assistant_enabled).collect();

    let updated = sqlx::query(
        "UPDATE party.companies AS c
         SET name = v.name, deleted_at = v.deleted_at, assistant_enabled = v.assistant_enabled,
             version = c.version + 1
         FROM UNNEST($1::uuid[], $2::text[], $3::timestamptz[], $4::bigint[], $5::boolean[])
              AS v(id, name, deleted_at, version, assistant_enabled)
         WHERE c.id = v.id AND c.version = v.version",
    )
    .bind(&ids)
    .bind(&names)
    .bind(&deleted_at)
    .bind(&versions)
    .bind(&assistant_enabled)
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

    write_members(conn, &members).await?;

    let requests: Vec<&CompanyPurgeRequest> = companies
        .iter()
        .filter_map(Company::purge_request)
        .collect();
    write_purge_requests(conn, &ids, &requests).await
}

async fn write_purge_requests(
    conn: &mut PgConnection,
    company_ids: &[Uuid],
    requests: &[&CompanyPurgeRequest],
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = requests.iter().map(|request| request.id()).collect();
    sqlx::query(
        "DELETE FROM party.company_purge_requests
         WHERE company_id = ANY($1) AND status = 'awaiting_code' AND NOT (id = ANY($2))",
    )
    .bind(company_ids)
    .bind(&ids)
    .execute(&mut *conn)
    .await?;

    if requests.is_empty() {
        return Ok(());
    }

    let request_company_ids: Vec<Uuid> = requests
        .iter()
        .map(|request| request.company_id())
        .collect();
    let requested_by: Vec<Uuid> = requests
        .iter()
        .map(|request| request.requested_by())
        .collect();
    let channels: Vec<&str> = requests
        .iter()
        .map(|request| request.channel().as_str())
        .collect();
    let statuses: Vec<&str> = requests
        .iter()
        .map(|request| request.status().as_str())
        .collect();
    let purge_at: Vec<Option<DateTime<Utc>>> =
        requests.iter().map(|request| request.purge_at()).collect();
    let canceled_by: Vec<Option<Uuid>> = requests
        .iter()
        .map(|request| request.canceled_by())
        .collect();
    let created_at: Vec<DateTime<Utc>> = requests
        .iter()
        .map(|request| request.created_at())
        .collect();
    let (owner_request_ids, owner_ids): (Vec<Uuid>, Vec<Uuid>) = requests
        .iter()
        .flat_map(|request| {
            request
                .owner_ids()
                .iter()
                .map(move |owner_id| (request.id(), *owner_id))
        })
        .unzip();

    sqlx::query(
        "INSERT INTO party.company_purge_requests
           (id, company_id, requested_by, channel, status, purge_at, canceled_by, created_at,
            owner_ids)
         SELECT v.*,
                ARRAY(SELECT o.owner_id
                      FROM UNNEST($9::uuid[], $10::uuid[])
                           WITH ORDINALITY AS o(request_id, owner_id, place)
                      WHERE o.request_id = v.id
                      ORDER BY o.place)
         FROM UNNEST($1::uuid[], $2::uuid[], $3::uuid[], $4::text[], $5::text[],
                     $6::timestamptz[], $7::uuid[], $8::timestamptz[])
              AS v(id, company_id, requested_by, channel, status, purge_at, canceled_by, created_at)
         ON CONFLICT (id) DO UPDATE SET
           status = EXCLUDED.status,
           purge_at = EXCLUDED.purge_at,
           canceled_by = EXCLUDED.canceled_by,
           owner_ids = EXCLUDED.owner_ids",
    )
    .bind(&ids)
    .bind(&request_company_ids)
    .bind(&requested_by)
    .bind(&channels)
    .bind(&statuses)
    .bind(&purge_at)
    .bind(&canceled_by)
    .bind(&created_at)
    .bind(&owner_request_ids)
    .bind(&owner_ids)
    .execute(&mut *conn)
    .await?;

    Ok(())
}

/// How many other purges the person asked for in the 24 hours before this request. His requests wait
/// for one another until the end of the transaction, so two at once don't both take the last place;
/// the one awaiting its code in the same company doesn't count, because this one replaces it.
async fn other_purges_asked(
    conn: &mut PgConnection,
    request: &CompanyPurgeRequest,
) -> Result<i64, RepositoryError> {
    let person = request.requested_by();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "party.company_purge_requests.requested_by:{person}"
        ))
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM party.company_purge_requests
         WHERE requested_by = $1 AND created_at > $2
           AND NOT (company_id = $3 AND status = 'awaiting_code')",
    )
    .bind(person)
    .bind(request.created_at() - chrono::TimeDelta::hours(24))
    .bind(request.company_id())
    .fetch_one(conn)
    .await?)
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

/// The person's creations wait for one another until the end of the transaction, so two at once
/// don't both take the last place. The companies he created are the ones his membership was born with.
async fn check_creator(conn: &mut PgConnection, company: &Company) -> Result<(), RepositoryError> {
    let Some(creator) = company.members().first().map(Member::user_id) else {
        return Ok(());
    };
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("party.companies.creator:{creator}"))
        .execute(&mut *conn)
        .await?;
    let (last_day, kept): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE c.created_at > $2),
                count(*) FILTER (WHERE c.deleted_at IS NULL)
         FROM party.members m
         JOIN party.companies c ON c.id = m.company_id
         WHERE m.user_id = $1 AND m.created_at <= c.created_at",
    )
    .bind(creator)
    .bind(company.created_at() - TimeDelta::hours(24))
    .fetch_one(conn)
    .await?;
    check_created(last_day, kept)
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

    async fn register(
        &self,
        company: &Company,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        check_creator(&mut tx, company).await?;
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

    async fn save_purge_request(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(request) = company.purge_request()
            && other_purges_asked(&mut tx, request).await?
                >= crate::enterprise::entities::company_purge_request::PURGE_REQUESTS_A_DAY
        {
            return Ok(false);
        }
        write_companies(&mut tx, std::slice::from_ref(company)).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn find_any(&self, id: Uuid) -> Result<Option<Company>, RepositoryError> {
        let rows =
            sqlx::query_as::<_, CompanyRow>(concat!(select_companies!(), " WHERE c.id = $1"))
                .bind(id)
                .fetch_all(&self.pool)
                .await?;
        Ok(self.assemble(rows).await?.pop())
    }

    async fn find_by_purge_request(
        &self,
        purge_request_id: Uuid,
    ) -> Result<Option<Company>, RepositoryError> {
        let rows = sqlx::query_as::<_, CompanyRow>(concat!(
            select_companies!(),
            " WHERE c.id = (SELECT r.company_id FROM party.company_purge_requests r WHERE r.id = $1)"
        ))
        .bind(purge_request_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(self.assemble(rows).await?.pop())
    }

    async fn list_removed_owned_by(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError> {
        let rows = sqlx::query_as::<_, CompanyRow>(concat!(
            select_companies!(),
            " WHERE c.deleted_at IS NOT NULL AND EXISTS (
                SELECT 1 FROM party.members m
                WHERE m.company_id = c.id AND m.user_id = $1
                  AND m.role = 'owner' AND m.deleted_at IS NULL)
              ORDER BY c.deleted_at DESC, c.id DESC LIMIT $2 OFFSET $3"
        ))
        .bind(user_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;

        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.companies c
             WHERE c.deleted_at IS NOT NULL AND EXISTS (
                SELECT 1 FROM party.members m
                WHERE m.company_id = c.id AND m.user_id = $1
                  AND m.role = 'owner' AND m.deleted_at IS NULL)",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page {
            items: self.assemble(rows).await?,
            total,
        })
    }

    async fn list_due_purge_company_ids(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT company_id FROM party.company_purge_requests
             WHERE status = 'scheduled' AND purge_at <= $1
             ORDER BY purge_at, company_id",
        )
        .bind(now)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn save_with_inbox(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        write_companies(&mut tx, std::slice::from_ref(company)).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }

    async fn purge(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        let locked: Option<i64> =
            sqlx::query_scalar("SELECT version FROM party.companies WHERE id = $1 FOR UPDATE")
                .bind(company.id())
                .fetch_optional(&mut *tx)
                .await?;
        if locked != Some(company.version()) {
            return Err(RepositoryError::Conflict(
                "party.companies.version".to_string(),
            ));
        }
        sqlx::query(
            "DELETE FROM party.company_links
             WHERE farm_company_id = $1 OR grain_merchant_company_id = $1",
        )
        .bind(company.id())
        .execute(&mut *tx)
        .await?;
        sqlx::query("SELECT id FROM party.partners WHERE company_id = $1 ORDER BY id FOR UPDATE")
            .bind(company.id())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM party.partner_phones WHERE company_id = $1")
            .bind(company.id())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM party.partner_documents WHERE company_id = $1")
            .bind(company.id())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM party.write_idempotency WHERE company_id = $1")
            .bind(company.id())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM party.partners WHERE company_id = $1")
            .bind(company.id())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM party.members WHERE company_id = $1")
            .bind(company.id())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM party.company_purge_requests WHERE company_id = $1")
            .bind(company.id())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM party.company_logos WHERE company_id = $1")
            .bind(company.id())
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM party.companies WHERE id = $1")
            .bind(company.id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::events::CompanyRemoved;

    use super::*;
    use crate::application::repositories::traits::company_repository::{
        COMPANIES_A_DAY_CONFLICT, COMPANIES_IN_ALL_CONFLICT, COMPANY_DOCUMENT_CONFLICT,
    };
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
    async fn a_stored_permission_this_version_does_not_know_is_still_read(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        let member = company
            .add_member(ana.id(), Role::Restricted, permissions(&["ticket:read"]))
            .unwrap()
            .id();
        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        sqlx::query("INSERT INTO party.member_permissions (member_id, permission) VALUES ($1, $2)")
            .bind(member)
            .bind("linked_ticket:manage")
            .execute(&pool)
            .await
            .unwrap();

        let loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();

        let read: Vec<&str> = loaded
            .active_member_of(ana.id())
            .unwrap()
            .permissions()
            .iter()
            .map(|permission| permission.as_str())
            .collect();
        assert_eq!(read, ["linked_ticket:manage", "ticket:read"]);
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
        loaded.purge_member(member_id, Utc::now()).unwrap();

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

        assert!(matches!(
            repository.register(&twin, &action(twin.id())).await,
            Err(RepositoryError::Conflict(index)) if index == COMPANY_DOCUMENT_CONFLICT
        ));

        company.remove();
        repository
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();
        assert!(repository.register(&twin, &action(twin.id())).await.is_ok());
    }

    fn farm(creator: &User, document: &str) -> Company {
        Company::new(
            "Fazenda",
            Document::new(document).unwrap(),
            CompanyKind::Farm,
            creator.id(),
        )
        .unwrap()
    }

    async fn created_two_days_ago(pool: &PgPool, creator: &User, how_many: i32) {
        sqlx::query(
            "WITH created AS (
               INSERT INTO party.companies (id, name, document, kind, version, created_at)
               SELECT gen_random_uuid(), 'Fazenda', lpad(n::text, 14, '0'), 'farm', 1,
                      now() - INTERVAL '2 days'
               FROM generate_series(1, $1) n
               RETURNING id, created_at)
             INSERT INTO party.members (id, company_id, user_id, role, created_at)
             SELECT gen_random_uuid(), id, $2, 'owner', created_at FROM created",
        )
        .bind(how_many)
        .bind(creator.id())
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_person_creates_five_companies_in_24_hours_even_with_two_at_once(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        created_two_days_ago(&pool, &owner, 3).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut removed = farm(&owner, "11444777000161");
        for company in [
            &removed,
            &farm(&owner, "52998224725"),
            &farm(&owner, "11144477735"),
            &farm(&owner, "12345678909"),
        ] {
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
        let (one, other) = (farm(&owner, "39053344705"), farm(&owner, "11222333000181"));
        let (of_one, of_other) = (action(one.id()), action(other.id()));

        let (first, second) = tokio::join!(
            repository.register(&one, &of_one),
            repository.register(&other, &of_other)
        );

        assert_ne!(first.is_ok(), second.is_ok());
        assert!(matches!(
            first.and(second),
            Err(RepositoryError::Conflict(limit)) if limit == COMPANIES_A_DAY_CONFLICT
        ));
        let of_ana = farm(&ana, "11444777000161");
        repository
            .register(&of_ana, &action(of_ana.id()))
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_person_creates_thirty_companies_and_a_removed_one_leaves_its_place(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        created_two_days_ago(&pool, &owner, 30).await;
        sqlx::query(
            "INSERT INTO party.members (id, company_id, user_id, role, created_at)
             SELECT gen_random_uuid(), id, $1, 'owner', now() FROM party.companies",
        )
        .bind(ana.id())
        .execute(&pool)
        .await
        .unwrap();
        let repository = PgCompanyRepository::new(pool.clone());
        let company = farm(&owner, "11444777000161");
        let of_ana = farm(&ana, "52998224725");

        let refused = repository.register(&company, &action(company.id())).await;
        repository
            .register(&of_ana, &action(of_ana.id()))
            .await
            .unwrap();
        sqlx::query(
            "UPDATE party.companies SET deleted_at = now() WHERE document = lpad('1', 14, '0')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let allowed = repository.register(&company, &action(company.id())).await;

        assert!(matches!(
            refused,
            Err(RepositoryError::Conflict(limit)) if limit == COMPANIES_IN_ALL_CONFLICT
        ));
        assert!(allowed.is_ok());
    }

    fn inbox_entry() -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.test",
        }
    }

    async fn registered_company(pool: &PgPool) -> (User, Company) {
        let owner = bruno();
        users(pool, &[&owner]).await;
        let company = company_owned_by(owner.id());
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        (owner, company)
    }

    async fn purge_rows(pool: &PgPool, company_id: Uuid) -> Vec<(String, Option<Uuid>)> {
        sqlx::query_as(
            "SELECT status, canceled_by FROM party.company_purge_requests
             WHERE company_id = $1 ORDER BY created_at, id",
        )
        .bind(company_id)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn saves_and_loads_the_purge_request_with_the_company(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let request = loaded
            .request_purge(owner.id(), Channel::WhatsApp)
            .unwrap()
            .clone();

        repository
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();

        let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let loaded_request = stored.purge_request().unwrap();
        assert_eq!(loaded_request.id(), request.id());
        assert_eq!(loaded_request.requested_by(), owner.id());
        assert_eq!(loaded_request.requested_by_name(), Some("Bruno"));
        assert_eq!(loaded_request.channel(), Channel::WhatsApp);
        assert_eq!(loaded_request.status(), request.status());
        assert_eq!(loaded_request.created_at(), request.created_at());
        let by_request = repository
            .find_by_purge_request(request.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(by_request.id(), company.id());
        assert!(
            repository
                .find_by_purge_request(Uuid::now_v7())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn each_purge_request_keeps_its_own_owners(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut shared = company_owned_by(owner.id());
        shared
            .add_member(ana.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        let mut alone = Company::new(
            "Fazenda",
            Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            ana.id(),
        )
        .unwrap();
        for company in [&shared, &alone] {
            repository
                .register(company, &action(company.id()))
                .await
                .unwrap();
        }
        shared = repository.find_any(shared.id()).await.unwrap().unwrap();
        alone = repository.find_any(alone.id()).await.unwrap().unwrap();
        shared.request_purge(owner.id(), Channel::Email).unwrap();
        alone.request_purge(ana.id(), Channel::Email).unwrap();
        let mut conn = pool.acquire().await.unwrap();
        write_companies(&mut conn, &[shared.clone(), alone.clone()])
            .await
            .unwrap();

        let owners_of = |company: Option<Company>| {
            company
                .unwrap()
                .purge_request()
                .unwrap()
                .owner_ids()
                .to_vec()
        };
        let mut stored = repository.find_any(shared.id()).await.unwrap();
        assert_eq!(owners_of(stored.clone()), [owner.id(), ana.id()]);
        assert_eq!(
            owners_of(repository.find_any(alone.id()).await.unwrap()),
            [ana.id()]
        );

        let company = stored.as_mut().unwrap();
        company.purge_members_of(ana.id()).unwrap();
        repository
            .save(company, &action(company.id()), &[])
            .await
            .unwrap();
        assert_eq!(
            owners_of(repository.find_any(shared.id()).await.unwrap()),
            [owner.id()]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_request_written_before_the_rule_has_no_owners(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        sqlx::query(
            "INSERT INTO party.company_purge_requests
               (id, company_id, requested_by, channel, status, purge_at, created_at)
             VALUES (gen_random_uuid(), $1, $2, 'email', 'scheduled', now(), now())",
        )
        .bind(company.id())
        .bind(owner.id())
        .execute(&pool)
        .await
        .unwrap();

        let stored = PgCompanyRepository::new(pool)
            .find_any(company.id())
            .await
            .unwrap()
            .unwrap();

        assert!(stored.purge_request().unwrap().owner_ids().is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_new_request_deletes_the_one_awaiting_its_code(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        for channel in [Channel::Email, Channel::WhatsApp] {
            let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
            loaded.request_purge(owner.id(), channel).unwrap();
            repository
                .save(&loaded, &action(company.id()), &[])
                .await
                .unwrap();
        }

        let rows = purge_rows(&pool, company.id()).await;
        assert_eq!(rows, [("awaiting_code".to_string(), None)]);
        let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert_eq!(stored.purge_request().unwrap().channel(), Channel::WhatsApp);
    }

    #[sqlx::test(migrations = false)]
    async fn a_canceled_request_is_kept_but_no_longer_loaded(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let request_id = loaded
            .request_purge(owner.id(), Channel::Email)
            .unwrap()
            .id();
        loaded
            .confirm_purge(request_id, owner.id(), Utc::now())
            .unwrap();
        repository
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();
        let mut scheduled = repository.find_by_id(company.id()).await.unwrap().unwrap();
        scheduled.cancel_purge(owner.id()).unwrap().unwrap();

        repository
            .save(&scheduled, &action(company.id()), &[])
            .await
            .unwrap();

        let mut stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert!(stored.purge_request().is_none());
        assert_eq!(
            purge_rows(&pool, company.id()).await,
            [("canceled".to_string(), Some(owner.id()))]
        );
        stored.request_purge(owner.id(), Channel::Email).unwrap();
        repository
            .save(&stored, &action(company.id()), &[])
            .await
            .unwrap();
        assert_eq!(purge_rows(&pool, company.id()).await.len(), 2);
    }

    async fn asks_for_the_purge(pool: &PgPool, company_id: Uuid, user_id: Uuid) -> bool {
        let repository = PgCompanyRepository::new(pool.clone());
        let mut company = repository.find_by_id(company_id).await.unwrap().unwrap();
        company.request_purge(user_id, Channel::Email).unwrap();
        repository
            .save_purge_request(&company, &action(company_id), &[])
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_person_asks_for_three_purges_in_24_hours_even_with_two_at_once(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let ana = ana();
        users(&pool, &[&ana]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut farm = Company::new(
            "Fazenda",
            Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            owner.id(),
        )
        .unwrap();
        farm.add_member(ana.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        repository
            .register(&farm, &action(farm.id()))
            .await
            .unwrap();
        for _ in 0..2 {
            assert!(asks_for_the_purge(&pool, company.id(), owner.id()).await);
            let mut asked = repository.find_by_id(company.id()).await.unwrap().unwrap();
            asked.cancel_purge(owner.id()).unwrap().unwrap();
            repository
                .save(&asked, &action(company.id()), &[])
                .await
                .unwrap();
        }

        let (of_company, of_farm) = tokio::join!(
            asks_for_the_purge(&pool, company.id(), owner.id()),
            asks_for_the_purge(&pool, farm.id(), owner.id())
        );

        assert_ne!(of_company, of_farm);
        let (third, fourth) = if of_company {
            (company.id(), farm.id())
        } else {
            (farm.id(), company.id())
        };
        assert!(
            purge_rows(&pool, fourth)
                .await
                .iter()
                .all(|(status, _)| status == "canceled")
        );
        assert!(asks_for_the_purge(&pool, third, owner.id()).await);
        assert!(!asks_for_the_purge(&pool, fourth, owner.id()).await);
        assert!(asks_for_the_purge(&pool, farm.id(), ana.id()).await);
        sqlx::query(
            "UPDATE party.company_purge_requests SET created_at = created_at - INTERVAL '24 hours'",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert!(asks_for_the_purge(&pool, fourth, owner.id()).await);
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_keeps_one_active_request_per_company_and_a_consistent_status(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let insert = |status: &'static str,
                      purge_at: Option<DateTime<Utc>>,
                      canceled_by: Option<Uuid>| {
            sqlx::query(
                "INSERT INTO party.company_purge_requests
                   (id, company_id, requested_by, channel, status, purge_at, canceled_by, created_at)
                 VALUES (gen_random_uuid(), $1, $2, 'email', $3, $4, $5, now())",
            )
            .bind(company.id())
            .bind(owner.id())
            .bind(status)
            .bind(purge_at)
            .bind(canceled_by)
            .execute(&pool)
        };

        insert("awaiting_code", None, None).await.unwrap();
        let second = insert("scheduled", Some(Utc::now()), None)
            .await
            .unwrap_err();
        let without_date = insert("exporting", None, None).await.unwrap_err();
        let canceled_by = insert("scheduled", Some(Utc::now()), Some(owner.id()))
            .await
            .unwrap_err();
        let unknown = insert("done", None, None).await.unwrap_err();
        insert("canceled", None, Some(owner.id())).await.unwrap();

        assert!(
            second
                .to_string()
                .contains("company_purge_requests_active_key")
        );
        assert!(
            without_date
                .to_string()
                .contains("company_purge_requests_purge_at_check")
        );
        assert!(
            canceled_by
                .to_string()
                .contains("company_purge_requests_canceled_by_check")
        );
        assert!(unknown.to_string().contains("check constraint"));
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_due_purges_of_active_and_removed_companies(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let request_id = loaded
            .request_purge(owner.id(), Channel::Email)
            .unwrap()
            .id();
        let confirmed_at = Utc::now();
        loaded
            .confirm_purge(request_id, owner.id(), confirmed_at)
            .unwrap();
        loaded.remove();
        repository
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();

        let early = repository
            .list_due_purge_company_ids(confirmed_at + TimeDelta::hours(23))
            .await
            .unwrap();
        let due = repository
            .list_due_purge_company_ids(confirmed_at + TimeDelta::hours(24))
            .await
            .unwrap();

        assert!(early.is_empty());
        assert_eq!(due, [company.id()]);
        let loaded = repository.find_any(due[0]).await.unwrap().unwrap();
        assert!(loaded.deleted_at().is_some());
        assert_eq!(loaded.purge_request().unwrap().id(), request_id);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_removed_companies_the_user_owns(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool);
        let mut owned = company_owned_by(ana.id());
        let mut restricted = Company::new(
            "Fazenda",
            Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            owner.id(),
        )
        .unwrap();
        restricted
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        let active = Company::new(
            "Ativa",
            Document::new("52998224725").unwrap(),
            CompanyKind::Farm,
            ana.id(),
        )
        .unwrap();
        for company in [&owned, &restricted, &active] {
            repository
                .register(company, &action(company.id()))
                .await
                .unwrap();
        }
        for company in [&mut owned, &mut restricted] {
            company.remove();
            repository
                .save(company, &action(company.id()), &[])
                .await
                .unwrap();
        }

        let page = repository
            .list_removed_owned_by(ana.id(), &PageRequest::new(Some(1), Some(20)).unwrap())
            .await
            .unwrap();

        assert_eq!(page.total, 1);
        assert_eq!(
            page.items.iter().map(Company::id).collect::<Vec<_>>(),
            [owned.id()]
        );
        assert!(repository.find_by_id(owned.id()).await.unwrap().is_none());
        assert!(repository.find_any(owned.id()).await.unwrap().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn save_with_inbox_writes_once_per_event(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        loaded.request_purge(owner.id(), Channel::Email).unwrap();
        let entry = inbox_entry();

        let first = repository
            .save_with_inbox(&loaded, &action(company.id()), &[], &entry)
            .await
            .unwrap();
        let again = repository
            .save_with_inbox(&loaded, &action(company.id()), &[], &entry)
            .await
            .unwrap();

        assert!(first);
        assert!(!again);
        let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert_eq!(stored.version(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_the_company_its_members_partners_and_requests(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        company
            .add_member(ana.id(), Role::Restricted, permissions(&["partner:read"]))
            .unwrap();
        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let mut partner =
            crate::application::usecases::fixtures::partner(company.id(), "João", "52998224725");
        partner.change_address(Some(
            shared_kernel::value_objects::Address::new(
                shared_kernel::value_objects::AddressFields {
                    street: "Rua".to_string(),
                    number: "1".to_string(),
                    complement: None,
                    district: "Centro".to_string(),
                    city: "Bauru".to_string(),
                    city_code: "3506003".to_string(),
                    state: "SP".to_string(),
                    zip: "17010000".to_string(),
                },
            )
            .unwrap(),
        ));
        crate::application::repositories::traits::partner_repository::PartnerRepository::register(
            &crate::infra::database::partner_repository::PgPartnerRepository::new(pool.clone()),
            &partner,
            &action(partner.id()),
        )
        .await
        .unwrap();
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let request_id = loaded
            .request_purge(owner.id(), Channel::Email)
            .unwrap()
            .id();
        loaded
            .confirm_purge(request_id, owner.id(), Utc::now() - TimeDelta::hours(25))
            .unwrap();
        loaded.start_purge(Utc::now()).unwrap();
        repository
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();
        let exporting = repository.find_any(company.id()).await.unwrap().unwrap();
        let entry = inbox_entry();
        let event = EventEnvelope::new(
            &anonymous(),
            &shared_kernel::events::CompanyPurged {
                company_id: company.id(),
            },
        );

        let mut saving = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *saving)
            .await
            .unwrap();
        sqlx::query("UPDATE party.partners SET name = name WHERE id = $1")
            .bind(partner.id())
            .execute(&mut *saving)
            .await
            .unwrap();
        let purge_action = action(company.id());
        let events = [event];
        let (purged, saved) = tokio::join!(
            repository.purge(&exporting, &purge_action, &events, &entry),
            async {
                crate::infra::database::testing::wait_for_a_row_lock_wait(&pool).await;
                sqlx::query("DELETE FROM party.partner_phones WHERE partner_id = $1")
                    .bind(partner.id())
                    .execute(&mut *saving)
                    .await?;
                saving.commit().await
            }
        );
        saved.unwrap();
        let purged = purged.unwrap();
        let again = repository
            .purge(&exporting, &action(company.id()), &[], &entry)
            .await
            .unwrap();

        assert!(purged);
        assert!(!again);
        for table in [
            "party.companies WHERE id = $1",
            "party.members WHERE company_id = $1",
            "party.partners WHERE company_id = $1",
            "party.partner_phones WHERE company_id = $1",
            "party.company_purge_requests WHERE company_id = $1",
        ] {
            let left: i64 =
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                    .bind(company.id())
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(left, 0, "{table}");
        }
        let addresses: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.partner_addresses WHERE partner_id = $1",
        )
        .bind(partner.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(addresses, 0);
        assert!(
            outbox_types(&pool)
                .await
                .contains(&"CompanyPurged".to_string())
        );
        let users_left: i64 = sqlx::query_scalar("SELECT count(*) FROM party.users")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(users_left, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_the_logo_of_that_company_only(pool: PgPool) {
        migrate(&pool).await;
        let (_, company) = registered_company(&pool).await;
        let other: Uuid = sqlx::query_scalar(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES (gen_random_uuid(), 'Fazenda Exemplo', '11444777000161', 'farm', 1, now())
             RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO party.company_logos
               (company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
                updated_by, updated_at)
             SELECT id, gen_random_uuid(), 'image/png', 300, 100, 1234,
                    decode(repeat('01', 32), 'hex'), gen_random_uuid(), now()
             FROM party.companies",
        )
        .execute(&pool)
        .await
        .unwrap();

        let repository = PgCompanyRepository::new(pool.clone());
        let loaded = repository.find_any(company.id()).await.unwrap().unwrap();
        repository
            .purge(&loaded, &action(company.id()), &[], &inbox_entry())
            .await
            .unwrap();

        let kept: Vec<Uuid> = sqlx::query_scalar("SELECT company_id FROM party.company_logos")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(kept, [other]);
    }

    #[sqlx::test(migrations = false)]
    async fn purge_with_a_stale_version_is_a_conflict_that_deletes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (_, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut renamed = repository.find_by_id(company.id()).await.unwrap().unwrap();
        renamed.rename("Outra").unwrap();
        repository
            .save(&renamed, &action(company.id()), &[])
            .await
            .unwrap();

        assert!(matches!(
            repository
                .purge(&company, &action(company.id()), &[], &inbox_entry())
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(repository.find_by_id(company.id()).await.unwrap().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_the_partner_documents_and_their_addresses(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let other = Company::new(
            "Fazenda Vizinha",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            shared_kernel::value_objects::CompanyKind::Farm,
            owner.id(),
        )
        .unwrap();
        repository
            .register(&other, &action(other.id()))
            .await
            .unwrap();
        let mut documents = Vec::new();
        for company_id in [company.id(), other.id()] {
            let partner =
                crate::application::usecases::fixtures::partner(company_id, "João", "52998224725");
            crate::application::repositories::traits::partner_repository::PartnerRepository::register(
                &crate::infra::database::partner_repository::PgPartnerRepository::new(pool.clone()),
                &partner,
                &action(partner.id()),
            )
            .await
            .unwrap();
            let document_id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO party.partner_documents
                   (id, company_id, partner_id, document, state_registration, created_at)
                 VALUES ($1, $2, $3, '52998224725', '123', now())",
            )
            .bind(document_id)
            .bind(company_id)
            .bind(partner.id())
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO party.partner_document_addresses
                   (document_id, company_id, street, number, district, city, city_code, state, zip)
                 VALUES ($1, $2, 'Rua', '1', 'Centro', 'Bauru', '3506003', 'SP', '17010000')",
            )
            .bind(document_id)
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO party.write_idempotency
                   (company_id, caller_kind, caller_id, key, request_hash, record_id, created_at)
                 VALUES ($1, 'user', $2, gen_random_uuid(), repeat('a', 64), $3, now())",
            )
            .bind(company_id)
            .bind(owner.id())
            .bind(partner.id())
            .execute(&pool)
            .await
            .unwrap();
            documents.push(document_id);
        }
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let request_id = loaded
            .request_purge(owner.id(), Channel::Email)
            .unwrap()
            .id();
        loaded
            .confirm_purge(request_id, owner.id(), Utc::now() - TimeDelta::hours(25))
            .unwrap();
        loaded.start_purge(Utc::now()).unwrap();
        repository
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();
        let purging = repository.find_any(company.id()).await.unwrap().unwrap();

        assert!(
            repository
                .purge(&purging, &action(company.id()), &[], &inbox_entry())
                .await
                .unwrap()
        );

        let left: Vec<(String, i64)> = sqlx::query_as(
            "SELECT 'documents', count(*) FROM party.partner_documents WHERE id = ANY($1)
             UNION ALL
             SELECT 'addresses', count(*) FROM party.partner_document_addresses WHERE document_id = ANY($1)",
        )
        .bind(&documents)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            left,
            [("documents".to_string(), 1), ("addresses".to_string(), 1)]
        );
        let keys: Vec<Uuid> = sqlx::query_scalar("SELECT company_id FROM party.write_idempotency")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(keys, [other.id()]);
        let kept: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.partner_documents WHERE company_id = $1",
        )
        .bind(other.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(kept, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn the_name_of_whoever_asked_is_null_once_that_user_is_removed(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        company
            .add_member(ana.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        repository
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        loaded.request_purge(ana.id(), Channel::Email).unwrap();
        repository
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();
        let named = repository.find_by_id(company.id()).await.unwrap().unwrap();

        sqlx::query("UPDATE party.users SET deleted_at = now() WHERE id = $1")
            .bind(ana.id())
            .execute(&pool)
            .await
            .unwrap();

        let unnamed = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert_eq!(
            named.purge_request().unwrap().requested_by_name(),
            Some("Ana")
        );
        let request = unnamed.purge_request().unwrap();
        assert_eq!(request.requested_by(), ana.id());
        assert_eq!(request.requested_by_name(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_removed_companies_newest_removal_first(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        users(&pool, &[&owner]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let created_first = company_owned_by(owner.id());
        let created_last = Company::new(
            "Fazenda",
            Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            owner.id(),
        )
        .unwrap();
        for company in [&created_first, &created_last] {
            repository
                .register(company, &action(company.id()))
                .await
                .unwrap();
        }
        for (company, removed_at) in [
            (&created_first, "2026-10-15T12:00:00Z"),
            (&created_last, "2026-10-14T12:00:00Z"),
        ] {
            sqlx::query("UPDATE party.companies SET deleted_at = $2 WHERE id = $1")
                .bind(company.id())
                .bind(removed_at.parse::<DateTime<Utc>>().unwrap())
                .execute(&pool)
                .await
                .unwrap();
        }

        let first_page = repository
            .list_removed_owned_by(owner.id(), &PageRequest::new(Some(1), Some(1)).unwrap())
            .await
            .unwrap();
        let second_page = repository
            .list_removed_owned_by(owner.id(), &PageRequest::new(Some(2), Some(1)).unwrap())
            .await
            .unwrap();

        assert_eq!(first_page.total, 2);
        assert_eq!(first_page.items[0].id(), created_first.id());
        assert_eq!(second_page.items[0].id(), created_last.id());
    }

    async fn due_company(pool: &PgPool) -> (User, Company) {
        let (owner, company) = registered_company(pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let request_id = loaded
            .request_purge(owner.id(), Channel::Email)
            .unwrap()
            .id();
        loaded
            .confirm_purge(request_id, owner.id(), Utc::now() - TimeDelta::hours(25))
            .unwrap();
        repository
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();
        (owner, company)
    }

    async fn with_a_second_owner(pool: &PgPool, company: &Company) -> User {
        let second = ana();
        users(pool, &[&second]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        loaded
            .add_member(second.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        repository
            .save(&loaded, &action(company.id()), &[])
            .await
            .unwrap();
        second
    }

    async fn event_count(pool: &PgPool, event_type: &str) -> usize {
        outbox_types(pool)
            .await
            .iter()
            .filter(|found| found.as_str() == event_type)
            .count()
    }

    fn canceled_event(company: &Company, canceled_by: Uuid) -> EventEnvelope {
        EventEnvelope::new(
            &anonymous(),
            &shared_kernel::events::CompanyPurgeCanceled {
                company_id: company.id(),
                company_name: company.name().to_string(),
                canceled_by: Some(canceled_by),
            },
        )
    }

    fn removed_event(company: &Company) -> EventEnvelope {
        EventEnvelope::new(
            &anonymous(),
            &CompanyRemoved {
                company_id: company.id(),
            },
        )
    }

    #[sqlx::test(migrations = false)]
    async fn a_start_racing_a_cancel_loses_to_the_cancel_and_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = due_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut canceling = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let mut starting = canceling.clone();
        canceling.cancel_purge(owner.id()).unwrap().unwrap();
        starting.start_purge(Utc::now()).unwrap();
        repository
            .save(
                &canceling,
                &action(company.id()),
                &[canceled_event(&company, owner.id())],
            )
            .await
            .unwrap();

        let started = repository
            .save(&starting, &action(company.id()), &[removed_event(&company)])
            .await;

        assert!(matches!(started, Err(RepositoryError::Conflict(_))));
        assert_eq!(
            purge_rows(&pool, company.id()).await,
            [("canceled".to_string(), Some(owner.id()))]
        );
        let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert!(stored.deleted_at().is_none());
        assert_eq!(event_count(&pool, "CompanyPurgeCanceled").await, 1);
        assert_eq!(event_count(&pool, "CompanyRemoved").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_cancel_racing_a_start_loses_to_the_start_and_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = due_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut starting = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let mut canceling = starting.clone();
        starting.start_purge(Utc::now()).unwrap();
        canceling.cancel_purge(owner.id()).unwrap().unwrap();
        repository
            .save(&starting, &action(company.id()), &[removed_event(&company)])
            .await
            .unwrap();

        let canceled = repository
            .save(
                &canceling,
                &action(company.id()),
                &[canceled_event(&company, owner.id())],
            )
            .await;

        assert!(matches!(canceled, Err(RepositoryError::Conflict(_))));
        assert_eq!(
            purge_rows(&pool, company.id()).await,
            [("exporting".to_string(), None)]
        );
        let stored = repository.find_any(company.id()).await.unwrap().unwrap();
        assert!(stored.deleted_at().is_some());
        assert!(stored.is_exporting());
        assert_eq!(event_count(&pool, "CompanyPurgeCanceled").await, 0);
        assert_eq!(event_count(&pool, "CompanyRemoved").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn two_owners_canceling_at_once_cancel_once(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = due_company(&pool).await;
        let second = with_a_second_owner(&pool, &company).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut first_copy = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let mut second_copy = first_copy.clone();
        first_copy.cancel_purge(owner.id()).unwrap().unwrap();
        second_copy.cancel_purge(second.id()).unwrap().unwrap();
        repository
            .save(
                &first_copy,
                &action(company.id()),
                &[canceled_event(&company, owner.id())],
            )
            .await
            .unwrap();

        let later = repository
            .save(
                &second_copy,
                &action(company.id()),
                &[canceled_event(&company, second.id())],
            )
            .await;

        assert!(matches!(later, Err(RepositoryError::Conflict(_))));
        assert_eq!(
            purge_rows(&pool, company.id()).await,
            [("canceled".to_string(), Some(owner.id()))]
        );
        assert_eq!(event_count(&pool, "CompanyPurgeCanceled").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn two_owners_asking_at_once_leave_one_request(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let second = with_a_second_owner(&pool, &company).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut first_copy = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let mut second_copy = first_copy.clone();
        let first = first_copy
            .request_purge(owner.id(), Channel::Email)
            .unwrap()
            .id();
        second_copy
            .request_purge(second.id(), Channel::WhatsApp)
            .unwrap();
        repository
            .save(&first_copy, &action(company.id()), &[])
            .await
            .unwrap();

        let later = repository
            .save(&second_copy, &action(company.id()), &[])
            .await;

        assert!(matches!(later, Err(RepositoryError::Conflict(_))));
        let stored = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert_eq!(stored.purge_request().unwrap().id(), first);
        assert_eq!(
            purge_rows(&pool, company.id()).await,
            [("awaiting_code".to_string(), None)]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_conflict_on_save_with_inbox_leaves_the_entry_free_for_the_retry(pool: PgPool) {
        migrate(&pool).await;
        let (owner, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut stale = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let mut concurrent = stale.clone();
        concurrent.rename("Outra").unwrap();
        repository
            .save(&concurrent, &action(company.id()), &[])
            .await
            .unwrap();
        stale.request_purge(owner.id(), Channel::Email).unwrap();
        let entry = inbox_entry();

        let conflict = repository
            .save_with_inbox(&stale, &action(company.id()), &[], &entry)
            .await;
        let inbox_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM party.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        let mut fresh = repository.find_by_id(company.id()).await.unwrap().unwrap();
        fresh.request_purge(owner.id(), Channel::Email).unwrap();
        let retried = repository
            .save_with_inbox(&fresh, &action(company.id()), &[], &entry)
            .await
            .unwrap();

        assert!(matches!(conflict, Err(RepositoryError::Conflict(_))));
        assert_eq!(inbox_rows, 0);
        assert!(retried);
        assert_eq!(
            purge_rows(&pool, company.id()).await,
            [("awaiting_code".to_string(), None)]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_conflict_on_purge_leaves_the_entry_free_and_the_retry_purges(pool: PgPool) {
        migrate(&pool).await;
        let (_, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let stale = repository.find_any(company.id()).await.unwrap().unwrap();
        let mut renamed = stale.clone();
        renamed.rename("Outra").unwrap();
        repository
            .save(&renamed, &action(company.id()), &[])
            .await
            .unwrap();
        let entry = inbox_entry();

        let conflict = repository
            .purge(&stale, &action(company.id()), &[], &entry)
            .await;
        let inbox_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM party.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        let current = repository.find_any(company.id()).await.unwrap().unwrap();
        let retried = repository
            .purge(&current, &action(company.id()), &[], &entry)
            .await
            .unwrap();

        assert!(matches!(conflict, Err(RepositoryError::Conflict(_))));
        assert_eq!(inbox_rows, 0);
        assert!(retried);
        assert!(repository.find_any(company.id()).await.unwrap().is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_of_a_company_already_gone_is_a_conflict_that_records_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (_, company) = registered_company(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let loaded = repository.find_any(company.id()).await.unwrap().unwrap();
        repository
            .purge(&loaded, &action(company.id()), &[], &inbox_entry())
            .await
            .unwrap();

        let again = repository
            .purge(&loaded, &action(company.id()), &[], &inbox_entry())
            .await;

        assert!(matches!(again, Err(RepositoryError::Conflict(_))));
        let inbox_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM party.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(inbox_rows, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_change_keeps_the_scheduled_request_of_the_company(pool: PgPool) {
        migrate(&pool).await;
        let (_, company) = due_company(&pool).await;
        let newcomer = ana();
        users(&pool, &[&newcomer]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let before = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let mut changed = before.clone();
        changed
            .add_member(
                newcomer.id(),
                Role::Restricted,
                permissions(&["partner:read"]),
            )
            .unwrap();

        repository
            .save(&changed, &action(company.id()), &[])
            .await
            .unwrap();

        let after = repository.find_by_id(company.id()).await.unwrap().unwrap();
        assert_eq!(after.version(), before.version() + 1);
        assert_eq!(after.purge_request(), before.purge_request());
        assert_eq!(
            purge_rows(&pool, company.id()).await,
            [("scheduled".to_string(), None)]
        );
    }

    enum Finish {
        Stay,
        Cancel,
        Start,
    }

    #[sqlx::test(migrations = false)]
    async fn only_the_scheduled_requests_are_due(pool: PgPool) {
        migrate(&pool).await;
        let owner = bruno();
        users(&pool, &[&owner]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let farm = |name: &str, document: &str| {
            Company::new(
                name,
                Document::new(document).unwrap(),
                CompanyKind::Farm,
                owner.id(),
            )
            .unwrap()
        };
        let awaiting = farm("Aguardando", "11444777000161");
        let scheduled = farm("Agendada", "52998224725");
        let canceled = farm("Cancelada", "11144477735");
        let exporting = farm("Exportando", "12345678909");
        let idle = farm("Sem pedido", "39053344705");
        for company in [&awaiting, &scheduled, &canceled, &exporting, &idle] {
            repository
                .register(company, &action(company.id()))
                .await
                .unwrap();
        }
        let drive = |company: &Company, confirm: bool, finish: Finish| {
            let repository = PgCompanyRepository::new(pool.clone());
            let (company_id, owner_id) = (company.id(), owner.id());
            async move {
                let mut loaded = repository.find_any(company_id).await.unwrap().unwrap();
                let request_id = loaded.request_purge(owner_id, Channel::Email).unwrap().id();
                if confirm {
                    loaded
                        .confirm_purge(request_id, owner_id, Utc::now() - TimeDelta::hours(30))
                        .unwrap();
                }
                match finish {
                    Finish::Cancel => {
                        loaded.cancel_purge(owner_id).unwrap().unwrap();
                    }
                    Finish::Start => {
                        loaded.start_purge(Utc::now()).unwrap();
                    }
                    Finish::Stay => {}
                }
                repository
                    .save(&loaded, &action(company_id), &[])
                    .await
                    .unwrap();
            }
        };
        drive(&awaiting, false, Finish::Stay).await;
        drive(&scheduled, true, Finish::Stay).await;
        drive(&canceled, true, Finish::Cancel).await;
        drive(&exporting, true, Finish::Start).await;

        let due = repository
            .list_due_purge_company_ids(Utc::now())
            .await
            .unwrap();

        assert_eq!(due, [scheduled.id()]);
        assert_eq!(
            purge_rows(&pool, exporting.id()).await,
            [("exporting".to_string(), None)]
        );
        assert_eq!(
            purge_rows(&pool, canceled.id()).await,
            [("canceled".to_string(), Some(owner.id()))]
        );
    }

    fn partner_address() -> shared_kernel::value_objects::Address {
        shared_kernel::value_objects::Address::new(shared_kernel::value_objects::AddressFields {
            street: "Rua".to_string(),
            number: "1".to_string(),
            complement: None,
            district: "Centro".to_string(),
            city: "Bauru".to_string(),
            city_code: "3506003".to_string(),
            state: "SP".to_string(),
            zip: "17010000".to_string(),
        })
        .unwrap()
    }

    async fn register_partner(pool: &PgPool, company_id: Uuid, name: &str) -> Uuid {
        let mut partner =
            crate::application::usecases::fixtures::partner(company_id, name, "52998224725");
        partner.change_address(Some(partner_address()));
        crate::application::repositories::traits::partner_repository::PartnerRepository::register(
            &crate::infra::database::partner_repository::PgPartnerRepository::new(pool.clone()),
            &partner,
            &action(partner.id()),
        )
        .await
        .unwrap();
        partner.id()
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_leaves_every_row_of_the_other_companies(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana) = (bruno(), ana());
        users(&pool, &[&owner, &ana]).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut purged = company_owned_by(owner.id());
        purged
            .add_member(ana.id(), Role::Restricted, permissions(&["partner:read"]))
            .unwrap();
        let mut kept = Company::new(
            "Fazenda",
            Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            ana.id(),
        )
        .unwrap();
        kept.add_member(
            owner.id(),
            Role::Restricted,
            permissions(&["partner:read", "partner:create"]),
        )
        .unwrap();
        for company in [&purged, &kept] {
            repository
                .register(company, &action(company.id()))
                .await
                .unwrap();
        }
        let purged_partner = register_partner(&pool, purged.id(), "João").await;
        let kept_partner = register_partner(&pool, kept.id(), "Maria").await;
        let mut exporting = repository.find_by_id(purged.id()).await.unwrap().unwrap();
        let request_id = exporting
            .request_purge(owner.id(), Channel::Email)
            .unwrap()
            .id();
        exporting
            .confirm_purge(request_id, owner.id(), Utc::now() - TimeDelta::hours(25))
            .unwrap();
        exporting.start_purge(Utc::now()).unwrap();
        repository
            .save(&exporting, &action(purged.id()), &[])
            .await
            .unwrap();
        let mut scheduled = repository.find_by_id(kept.id()).await.unwrap().unwrap();
        let kept_request = scheduled
            .request_purge(ana.id(), Channel::WhatsApp)
            .unwrap()
            .id();
        scheduled
            .confirm_purge(kept_request, ana.id(), Utc::now())
            .unwrap();
        repository
            .save(&scheduled, &action(kept.id()), &[])
            .await
            .unwrap();
        let loaded = repository.find_any(purged.id()).await.unwrap().unwrap();

        repository
            .purge(&loaded, &action(purged.id()), &[], &inbox_entry())
            .await
            .unwrap();

        let count = |query: &'static str, id: Uuid| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, i64>(query)
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap()
            }
        };
        assert_eq!(
            count(
                "SELECT count(*) FROM party.members WHERE company_id = $1",
                purged.id()
            )
            .await,
            0
        );
        assert_eq!(
            count(
                "SELECT count(*) FROM party.member_permissions p
                 JOIN party.members m ON m.id = p.member_id WHERE m.company_id = $1",
                purged.id()
            )
            .await,
            0
        );
        assert_eq!(
            count(
                "SELECT count(*) FROM party.partners WHERE id = $1",
                purged_partner
            )
            .await,
            0
        );
        assert_eq!(
            count(
                "SELECT count(*) FROM party.partner_addresses WHERE partner_id = $1",
                purged_partner
            )
            .await,
            0
        );
        assert_eq!(
            count(
                "SELECT count(*) FROM party.companies WHERE id = $1",
                kept.id()
            )
            .await,
            1
        );
        assert_eq!(
            count(
                "SELECT count(*) FROM party.members WHERE company_id = $1",
                kept.id()
            )
            .await,
            2
        );
        assert_eq!(
            count(
                "SELECT count(*) FROM party.member_permissions p
                 JOIN party.members m ON m.id = p.member_id WHERE m.company_id = $1",
                kept.id()
            )
            .await,
            2
        );
        assert_eq!(
            count(
                "SELECT count(*) FROM party.partners WHERE id = $1",
                kept_partner
            )
            .await,
            1
        );
        assert_eq!(
            count(
                "SELECT count(*) FROM party.partner_addresses WHERE partner_id = $1",
                kept_partner
            )
            .await,
            1
        );
        assert_eq!(
            purge_rows(&pool, kept.id()).await,
            [("scheduled".to_string(), None)]
        );
        assert!(purge_rows(&pool, purged.id()).await.is_empty());
    }
}
