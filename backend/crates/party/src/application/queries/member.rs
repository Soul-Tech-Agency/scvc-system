use std::collections::{BTreeSet, HashMap};

use shared_kernel::RepositoryError;
use shared_kernel::value_objects::{CompanyKind, Email, Phone};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    pub owner: bool,
    pub permissions: BTreeSet<String>,
    pub kind: CompanyKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedMembership {
    pub(crate) membership: Membership,
    pub(crate) company_name: String,
}

#[derive(FromRow)]
struct MembershipRow {
    role: String,
    kind: String,
    company_name: String,
    permissions: Vec<String>,
}

const FIND_MEMBERSHIP: &str = "
SELECT m.role, c.kind, c.name AS company_name,
       COALESCE(array_agg(p.permission ORDER BY p.permission) FILTER (WHERE p.permission IS NOT NULL), ARRAY[]::TEXT[]) AS permissions
FROM party.members m
JOIN party.companies c ON c.id = m.company_id
LEFT JOIN party.member_permissions p ON p.member_id = m.id
WHERE m.company_id = $1 AND m.user_id = $2 AND m.deleted_at IS NULL AND c.deleted_at IS NULL
GROUP BY m.id, c.kind, c.name";

pub async fn find_membership(
    pool: &PgPool,
    company_id: Uuid,
    user_id: Uuid,
) -> Result<Option<Membership>, RepositoryError> {
    Ok(find_named_membership(pool, company_id, user_id)
        .await?
        .map(|named| named.membership))
}

pub(crate) async fn find_named_membership(
    pool: &PgPool,
    company_id: Uuid,
    user_id: Uuid,
) -> Result<Option<NamedMembership>, RepositoryError> {
    let row = sqlx::query_as::<_, MembershipRow>(FIND_MEMBERSHIP)
        .bind(company_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    row.map(|row| {
        let owner = row.role == "owner";
        Ok(NamedMembership {
            membership: Membership {
                owner,
                permissions: if owner {
                    BTreeSet::new()
                } else {
                    row.permissions.into_iter().collect()
                },
                kind: row.kind.parse().map_err(corrupt)?,
            },
            company_name: row.company_name,
        })
    })
    .transpose()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberContact {
    pub user_id: Uuid,
    pub name: String,
    pub email: Email,
    pub phone: Phone,
    pub owner: bool,
}

#[derive(FromRow)]
struct MemberContactRow {
    user_id: Uuid,
    name: String,
    email: String,
    phone: String,
    role: String,
}

const FIND_MEMBER_CONTACTS: &str = "
SELECT u.id AS user_id, u.name, u.email, u.phone, m.role
FROM party.members m
JOIN party.companies c ON c.id = m.company_id
JOIN party.users u ON u.id = m.user_id
WHERE m.company_id = $1 AND m.deleted_at IS NULL AND c.deleted_at IS NULL AND u.deleted_at IS NULL
ORDER BY m.created_at, m.id";

pub async fn find_member_contacts(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<MemberContact>, RepositoryError> {
    let rows = sqlx::query_as::<_, MemberContactRow>(FIND_MEMBER_CONTACTS)
        .bind(company_id)
        .fetch_all(pool)
        .await?;
    rows.into_iter()
        .map(|row| {
            Ok(MemberContact {
                user_id: row.user_id,
                name: row.name,
                email: Email::new(&row.email).map_err(corrupt)?,
                phone: Phone::new(&row.phone).map_err(corrupt)?,
                owner: row.role == "owner",
            })
        })
        .collect()
}

const FIND_MEMBER_NAMES: &str = "
SELECT DISTINCT u.id, u.name
FROM party.users u
JOIN party.members m ON m.user_id = u.id
WHERE m.company_id = $1 AND u.id = ANY($2)";

pub async fn find_member_names(
    pool: &PgPool,
    company_id: Uuid,
    user_ids: &[Uuid],
) -> Result<HashMap<Uuid, String>, RepositoryError> {
    if user_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, (Uuid, String)>(FIND_MEMBER_NAMES)
        .bind(company_id)
        .bind(user_ids)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().collect())
}
