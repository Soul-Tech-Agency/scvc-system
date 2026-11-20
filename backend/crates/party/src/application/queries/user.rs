use shared_kernel::RepositoryError;
use shared_kernel::value_objects::{Email, Phone};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{corrupt, repository_error};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contact {
    Email(Email),
    Phone(Phone),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSummary {
    pub id: Uuid,
    pub email: Email,
    pub phone: Phone,
    pub confirmed: bool,
}

#[derive(FromRow)]
struct UserSummaryRow {
    id: Uuid,
    email: String,
    phone: String,
    confirmed: bool,
}

const FIND_BY_EMAIL: &str = "
SELECT id, email, phone, confirmed_at IS NOT NULL AS confirmed
FROM party.users
WHERE email = $1 AND deleted_at IS NULL";

const FIND_BY_PHONE: &str = "
SELECT id, email, phone, confirmed_at IS NOT NULL AS confirmed
FROM party.users
WHERE phone = $1 AND deleted_at IS NULL";

pub async fn find_user_by_contact(
    pool: &PgPool,
    contact: &Contact,
) -> Result<Option<UserSummary>, RepositoryError> {
    let (sql, value) = match contact {
        Contact::Email(email) => (FIND_BY_EMAIL, email.as_str()),
        Contact::Phone(phone) => (FIND_BY_PHONE, phone.as_str()),
    };
    let row = sqlx::query_as::<_, UserSummaryRow>(sql)
        .bind(value)
        .fetch_optional(pool)
        .await
        .map_err(repository_error)?;
    row.map(|row| {
        Ok(UserSummary {
            id: row.id,
            email: Email::new(&row.email).map_err(corrupt)?,
            phone: Phone::new(&row.phone).map_err(corrupt)?,
            confirmed: row.confirmed,
        })
    })
    .transpose()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserContact {
    pub user_id: Uuid,
    pub name: String,
    pub email: Email,
    pub phone: Phone,
}

#[derive(FromRow)]
struct UserContactRow {
    id: Uuid,
    name: String,
    email: String,
    phone: String,
}

const FIND_USER_CONTACTS: &str = "
SELECT id, name, email, phone
FROM party.users
WHERE id = ANY($1) AND deleted_at IS NULL";

pub async fn find_user_contacts(
    pool: &PgPool,
    ids: &[Uuid],
) -> Result<Vec<UserContact>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, UserContactRow>(FIND_USER_CONTACTS)
        .bind(ids)
        .fetch_all(pool)
        .await
        .map_err(repository_error)?;
    rows.into_iter()
        .map(|row| {
            Ok(UserContact {
                user_id: row.id,
                name: row.name,
                email: Email::new(&row.email).map_err(corrupt)?,
                phone: Phone::new(&row.phone).map_err(corrupt)?,
            })
        })
        .collect()
}
