use std::collections::BTreeSet;
use std::time::Duration;

use chrono::{DateTime, Utc};
use shared_kernel::text::normalize_for_search;
use shared_kernel::value_objects::{Channel, CompanyKind, Document, Phone};
use shared_kernel::{RepositoryError, contention};
use sqlx::{PgExecutor, PgPool};
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::partner_document_repository::display_order;
use super::partner_repository::{AddressRow, partner_types};
use super::payment_account_repository::AccountRow;
use super::{corrupt, stored_email};
use crate::application::queries::company::{AssistantCompany, CompanyLinkSummary, CompanySummary};
use crate::application::queries::member::{
    MemberContact, MemberName, MemberPerson, MembershipSummary,
};
use crate::application::queries::partner::{
    EmployeePartner, FiscalDocument, PartnerDetails, PartnerDocument, PartnerPrint, PartnerRef,
    PartnerSummary,
};
use crate::application::queries::payment_account::PaymentAccountSummary;
use crate::application::queries::user::{UserContact, UserSummary};
use crate::enterprise::entities::member::joined_on;
use crate::enterprise::value_objects::contact::Contact;
use crate::enterprise::value_objects::member::role::Role;

/// How many searches for partners with the same name run at a time in the process.
static NAMESAKE_TURNS: Semaphore = Semaphore::const_new(2);
const NAMESAKE_WAIT: Duration = Duration::from_secs(2);

#[derive(sqlx::FromRow)]
struct PartnerDetailsRow {
    id: Uuid,
    name: String,
    document: Option<String>,
    state_registration: Option<String>,
    #[sqlx(flatten)]
    address: AddressRow,
}

#[derive(sqlx::FromRow)]
struct ContactRow {
    id: Uuid,
    name: String,
    email: Option<String>,
    email_proven: bool,
    phone: String,
    phone_proven: bool,
    owner: bool,
    joined_at: DateTime<Utc>,
}

pub async fn find_partners(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PartnerSummary>, RepositoryError> {
    let rows: Vec<(Uuid, String, Vec<String>)> = sqlx::query_as(
        "SELECT id, name, types FROM party.partners
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(executor)
    .await?;

    rows.into_iter()
        .map(|(id, name, types)| {
            Ok(PartnerSummary {
                id,
                name,
                types: partner_types(&types)?,
            })
        })
        .collect()
}

pub async fn search_partner_ids(
    pool: &PgPool,
    company_id: Uuid,
    term: &str,
    limit: u32,
) -> Result<Vec<Uuid>, RepositoryError> {
    let term = normalize_for_search(term);
    if term.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM party.partners
         WHERE company_id = $1 AND normalized_name LIKE $2 ESCAPE '\\'
         ORDER BY normalized_name, id
         LIMIT $3",
    )
    .bind(company_id)
    .bind(contains_pattern(&term))
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(ids)
}

fn contains_pattern(term: &str) -> String {
    let escaped = term
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

pub async fn find_partners_by_document(
    pool: &PgPool,
    company_id: Uuid,
    documents: &[Document],
) -> Result<Vec<PartnerRef>, RepositoryError> {
    let documents: Vec<&str> = documents.iter().map(Document::as_str).collect();
    let rows: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT id, name, document, removed FROM (
           SELECT id, name, document, false AS removed, 0 AS bucket, NULL::timestamptz AS deleted_at
           FROM party.partners
           WHERE company_id = $1 AND document = ANY($2) AND deleted_at IS NULL
           UNION ALL
           SELECT p.id, p.name, d.document, false, 0, NULL
           FROM party.partner_documents d
           JOIN party.partners p ON p.company_id = d.company_id AND p.id = d.partner_id
           WHERE d.company_id = $1 AND d.document = ANY($2) AND length(d.document) = 14
             AND d.removed_at IS NULL AND p.document IS NULL AND p.deleted_at IS NULL
           UNION ALL
           SELECT id, name, document, true, 1, deleted_at
           FROM party.partners
           WHERE company_id = $1 AND document = ANY($2) AND deleted_at IS NOT NULL
           UNION ALL
           SELECT p.id, p.name, d.document, true, 1, p.deleted_at
           FROM party.partners p
           JOIN party.partner_documents d ON d.company_id = p.company_id AND d.partner_id = p.id
             AND d.removed_at = p.deleted_at
           WHERE p.company_id = $1 AND p.document IS NULL AND p.deleted_at IS NOT NULL
             AND d.document = ANY($2)
         ) found
         ORDER BY document, bucket, deleted_at DESC, id",
    )
    .bind(company_id)
    .bind(&documents)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|(id, name, document, removed)| {
            Ok(PartnerRef {
                id,
                name,
                document: Document::new(&document).map_err(corrupt)?,
                removed,
            })
        })
        .collect()
}

pub async fn find_employee_partners(
    pool: &PgPool,
    company_id: Uuid,
    former_ids: &[Uuid],
) -> Result<Vec<EmployeePartner>, RepositoryError> {
    let rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT p.id, p.name, COALESCE(p.document, d.document)
         FROM party.partners p
         LEFT JOIN party.partner_documents d ON p.document IS NULL
           AND d.company_id = p.company_id AND d.partner_id = p.id
           AND d.removed_at IS NOT DISTINCT FROM p.deleted_at
         WHERE p.company_id = $1 AND ('employee' = ANY(p.types) OR p.id = ANY($2))
         ORDER BY p.id, d.document",
    )
    .bind(company_id)
    .bind(former_ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(id, name, document)| EmployeePartner { id, name, document })
        .collect())
}

/// The documents removed from `partner_ids`, but the company's own and those that a partner has now:
/// one that another partner took is his. Those that a removed partner had on leaving are in
/// `find_employee_partners`.
pub async fn find_removed_employee_documents(
    pool: &PgPool,
    company_id: Uuid,
    partner_ids: &[Uuid],
) -> Result<Vec<EmployeePartner>, RepositoryError> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT DISTINCT p.id, p.name, d.document
         FROM party.partner_documents d
         JOIN party.partners p ON p.company_id = d.company_id AND p.id = d.partner_id
         WHERE d.company_id = $1 AND d.partner_id = ANY($2)
           AND d.removed_at IS DISTINCT FROM p.deleted_at
           AND NOT EXISTS (
             SELECT 1 FROM party.partner_documents held
             WHERE held.company_id = d.company_id AND held.document = d.document
               AND held.removed_at IS NULL)
           AND NOT EXISTS (
             SELECT 1 FROM party.companies c WHERE c.id = d.company_id AND c.document = d.document)
         ORDER BY p.id, d.document",
    )
    .bind(company_id)
    .bind(partner_ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(id, name, document)| EmployeePartner {
            id,
            name,
            document: Some(document),
        })
        .collect())
}

/// The names of the company's other live partners that hold, as whole words, the full name of one
/// of `partner_ids`. At most 2 searches run at a time: one that waits more than 2 seconds for its
/// turn, or takes more than 2, gives none.
pub async fn find_partner_namesakes(
    pool: &PgPool,
    company_id: Uuid,
    partner_ids: &[Uuid],
) -> Result<Vec<String>, RepositoryError> {
    namesakes_in_turn(pool, company_id, partner_ids, &NAMESAKE_TURNS).await
}

async fn namesakes_in_turn(
    pool: &PgPool,
    company_id: Uuid,
    partner_ids: &[Uuid],
    turns: &Semaphore,
) -> Result<Vec<String>, RepositoryError> {
    let Ok(Ok(_turn)) = tokio::time::timeout(NAMESAKE_WAIT, turns.acquire()).await else {
        tracing::warn!(%company_id, "no turn to search for partners with the same name");
        return Ok(Vec::new());
    };
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '2s'")
        .execute(&mut *tx)
        .await?;
    let found: Result<Vec<String>, sqlx::Error> = sqlx::query_scalar(
        "SELECT DISTINCT other.name
         FROM party.partners named
         JOIN party.partners other ON other.company_id = named.company_id
           AND strpos(' ' || other.normalized_name || ' ', ' ' || named.normalized_name || ' ') > 0
         WHERE named.company_id = $1 AND named.id = ANY($2)
           AND NOT (other.id = ANY($2)) AND other.deleted_at IS NULL
         ORDER BY other.name",
    )
    .bind(company_id)
    .bind(partner_ids)
    .fetch_all(&mut *tx)
    .await;
    match found.map_err(|error| contention(error.into())) {
        Err(RepositoryError::Conflict(_)) => {
            tracing::warn!(%company_id, "the search for partners with the same name was cut");
            Ok(Vec::new())
        }
        found => found,
    }
}

pub async fn find_primary_payment_accounts(
    pool: &PgPool,
    company_id: Uuid,
    partner_ids: &[Uuid],
) -> Result<Vec<PaymentAccountSummary>, RepositoryError> {
    let rows: Vec<AccountRow> = sqlx::query_as(
        "SELECT a.id, a.company_id, a.partner_id, a.method, a.pix_key_type, a.pix_key,
                a.bank_code, a.branch, a.number, a.account_kind, a.holder_name,
                a.holder_document, a.notes, a.is_primary, a.created_at, a.deleted_at
         FROM party.partner_payment_accounts a
         JOIN party.partners p ON p.id = a.partner_id
         WHERE a.company_id = $1 AND p.company_id = $1 AND a.partner_id = ANY($2)
           AND a.is_primary AND a.deleted_at IS NULL AND p.deleted_at IS NULL
         ORDER BY a.partner_id",
    )
    .bind(company_id)
    .bind(partner_ids)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|row| {
            let account = row.into_account()?;
            let pix = account.details().pix_key();
            let bank = account.details().bank_account();
            Ok(PaymentAccountSummary {
                partner_id: account.partner_id(),
                account_id: account.id(),
                method: account.method().as_str().to_string(),
                pix_key_type: pix.map(|key| key.key_type().as_str().to_string()),
                pix_key: pix.map(|key| key.as_str().to_string()),
                bank_code: bank.map(|bank| bank.bank_code().to_string()),
                branch: bank.map(|bank| bank.branch().to_string()),
                number: bank.map(|bank| bank.number().to_string()),
                account_kind: bank.map(|bank| bank.kind().as_str().to_string()),
                holder_name: account.holder().map(|holder| holder.name().to_string()),
                holder_document: account.holder().map(|holder| holder.document().clone()),
                notes: account.notes().map(str::to_string),
            })
        })
        .collect()
}

pub async fn find_partner_documents(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PartnerDocument>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT id, name, document FROM party.partners
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, document)| PartnerDocument {
            id,
            name,
            document: document.and_then(|document| Document::new(&document).ok()),
        })
        .collect())
}

#[derive(sqlx::FromRow)]
struct FiscalDocumentRow {
    id: Uuid,
    partner_id: Uuid,
    unit_name: Option<String>,
    document: String,
    state_registration: Option<String>,
    removed: bool,
    #[sqlx(flatten)]
    address: AddressRow,
}

/// The partner keeps the address of a removed document, so a document without one of its own
/// takes the partner's only when he never had another. A removed one whose number was corrected has
/// the id of the document in use and isn't another: the two have the same creation date.
pub async fn find_fiscal_documents(
    pool: &PgPool,
    company_id: Uuid,
    partner_ids: &[Uuid],
) -> Result<Vec<FiscalDocument>, RepositoryError> {
    if partner_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<FiscalDocumentRow> = sqlx::query_as(concat!(
        "SELECT COALESCE(in_use.id, d.id) AS id, d.partner_id, d.unit_name, d.document,
                d.state_registration, d.removed_at IS NOT NULL AS removed,
                COALESCE(a.street, p.street) AS street, COALESCE(a.number, p.number) AS number,
                COALESCE(a.complement, p.complement) AS complement,
                COALESCE(a.district, p.district) AS district, COALESCE(a.city, p.city) AS city,
                COALESCE(a.city_code, p.city_code) AS city_code,
                COALESCE(a.state, p.state) AS state, COALESCE(a.zip, p.zip) AS zip
         FROM party.partner_documents d
         LEFT JOIN party.partner_document_addresses a
           ON a.document_id = d.id AND a.company_id = d.company_id
         LEFT JOIN party.partner_addresses p
           ON a.document_id IS NULL AND p.partner_id = d.partner_id
          AND NOT EXISTS (
            SELECT 1 FROM party.partner_documents other
            WHERE other.company_id = d.company_id AND other.partner_id = d.partner_id
              AND other.created_at <> d.created_at)
         LEFT JOIN party.partner_documents in_use
           ON d.removed_at IS NOT NULL AND in_use.company_id = d.company_id
          AND in_use.partner_id = d.partner_id AND in_use.removed_at IS NULL
          AND in_use.created_at = d.created_at
         WHERE d.company_id = $1 AND d.partner_id = ANY($2)",
        display_order!()
    ))
    .bind(company_id)
    .bind(partner_ids)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|row| {
            Ok(FiscalDocument {
                id: row.id,
                partner_id: row.partner_id,
                unit_name: row.unit_name,
                document: Document::new(&row.document).map_err(corrupt)?,
                state_registration: row.state_registration,
                address: row.address.into_address()?,
                removed: row.removed,
            })
        })
        .collect()
}

pub async fn find_partner_details(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PartnerDetails>, RepositoryError> {
    let rows: Vec<PartnerDetailsRow> = sqlx::query_as(
        "SELECT p.id, p.name, p.document, p.state_registration,
                a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
         FROM party.partners p
         LEFT JOIN party.partner_addresses a ON a.partner_id = p.id
         WHERE p.company_id = $1 AND p.id = ANY($2) AND p.deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|row| {
            Ok(PartnerDetails {
                id: row.id,
                name: row.name,
                document: row
                    .document
                    .as_deref()
                    .map(Document::new)
                    .transpose()
                    .map_err(corrupt)?,
                state_registration: row.state_registration,
                address: row.address.into_address()?,
            })
        })
        .collect()
}

#[derive(sqlx::FromRow)]
struct PartnerPrintRow {
    id: Uuid,
    name: String,
    document: Option<String>,
    state_registration: Option<String>,
    phone: String,
    removed: bool,
    fiscal_documents: i64,
    #[sqlx(flatten)]
    address: AddressRow,
}

pub async fn find_partners_for_print(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PartnerPrint>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<PartnerPrintRow> = sqlx::query_as(
        "SELECT p.id, p.name, p.document, p.state_registration, p.phone,
                p.deleted_at IS NOT NULL AS removed,
                (SELECT count(*) FROM party.partner_documents d
                 WHERE d.company_id = p.company_id AND d.partner_id = p.id
                   AND d.removed_at IS NULL) AS fiscal_documents,
                a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
         FROM party.partners p
         LEFT JOIN party.partner_addresses a ON a.partner_id = p.id
           AND NOT EXISTS (
             SELECT 1 FROM party.partner_documents d
             JOIN party.partner_documents other ON other.company_id = d.company_id
               AND other.partner_id = d.partner_id AND other.created_at <> d.created_at
             WHERE d.company_id = p.company_id AND d.partner_id = p.id AND d.removed_at IS NULL
               AND NOT EXISTS (
                 SELECT 1 FROM party.partner_document_addresses own
                 WHERE own.document_id = d.id))
         WHERE p.company_id = $1 AND p.id = ANY($2)
         ORDER BY p.id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let single = row.fiscal_documents <= 1;
            PartnerPrint {
                id: row.id,
                name: row.name,
                document: row
                    .document
                    .filter(|_| single)
                    .and_then(|document| Document::new(&document).ok()),
                state_registration: row.state_registration.filter(|_| single),
                address: if single {
                    row.address.into_address().ok().flatten()
                } else {
                    None
                },
                phone: Some(row.phone)
                    .filter(|phone| !phone.is_empty())
                    .and_then(|phone| Phone::new(&phone).ok()),
                removed: row.removed,
            }
        })
        .collect())
}

pub async fn find_membership(
    pool: &PgPool,
    company_id: Uuid,
    user_id: Uuid,
) -> Result<Option<MembershipSummary>, RepositoryError> {
    let row: Option<(Uuid, String, Vec<String>, String)> = sqlx::query_as(
        "SELECT m.id, m.role,
                ARRAY(SELECT p.permission FROM party.member_permissions p
                      WHERE p.member_id = m.id ORDER BY p.permission),
                c.kind
         FROM party.members m
         JOIN party.companies c ON c.id = m.company_id
         WHERE m.company_id = $1 AND m.user_id = $2
           AND m.deleted_at IS NULL AND c.deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    row.map(|(member_id, role, permissions, kind)| {
        Ok(MembershipSummary {
            member_id,
            owner: role.parse::<Role>().map_err(corrupt)? == Role::Owner,
            permissions: permissions.into_iter().collect::<BTreeSet<_>>(),
            company_kind: kind.parse::<CompanyKind>().map_err(corrupt)?,
        })
    })
    .transpose()
}

pub async fn find_assistant_companies(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<AssistantCompany>, RepositoryError> {
    let rows: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT c.id, c.name, m.role, c.assistant_enabled
         FROM party.members m
         JOIN party.companies c ON c.id = m.company_id
         WHERE m.user_id = $1
           AND m.deleted_at IS NULL AND c.deleted_at IS NULL
         ORDER BY c.name, c.id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|(company_id, name, role, assistant_enabled)| {
            Ok(AssistantCompany {
                company_id,
                name,
                owner: role.parse::<Role>().map_err(corrupt)? == Role::Owner,
                assistant_enabled,
            })
        })
        .collect()
}

pub async fn find_current_member_names(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<MemberName>, RepositoryError> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT u.id, u.name
         FROM party.members m
         JOIN party.users u ON u.id = m.user_id
         WHERE m.company_id = $1 AND m.deleted_at IS NULL AND u.deleted_at IS NULL
         ORDER BY m.created_at, m.id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(user_id, name)| MemberName { user_id, name })
        .collect())
}

pub async fn find_member_people(
    pool: &PgPool,
    company_id: Uuid,
    user_ids: &[Uuid],
) -> Result<Vec<MemberPerson>, RepositoryError> {
    let rows: Vec<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT u.id, u.name, bool_or(m.deleted_at IS NULL)
         FROM party.members m
         JOIN party.users u ON u.id = m.user_id
         JOIN party.companies c ON c.id = m.company_id
         WHERE m.company_id = $1 AND m.user_id = ANY($2)
           AND u.deleted_at IS NULL AND c.deleted_at IS NULL
         GROUP BY u.id, u.name
         ORDER BY u.id",
    )
    .bind(company_id)
    .bind(user_ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(user_id, name, current)| MemberPerson {
            user_id,
            name,
            current,
        })
        .collect())
}

pub async fn find_member_contacts(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<MemberContact>, RepositoryError> {
    let rows: Vec<ContactRow> = sqlx::query_as(
        "SELECT u.id, u.name, u.email, u.email_proven_at IS NOT NULL AS email_proven, u.phone,
                u.phone_proven_at IS NOT NULL AS phone_proven, m.role = 'owner' AS owner,
                m.created_at AS joined_at
         FROM party.members m
         JOIN party.users u ON u.id = m.user_id
         JOIN party.companies c ON c.id = m.company_id
         WHERE m.company_id = $1
           AND m.deleted_at IS NULL AND u.deleted_at IS NULL AND c.deleted_at IS NULL
         ORDER BY m.created_at, m.id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|row| {
            Ok(MemberContact {
                user_id: row.id,
                name: row.name,
                email: stored_email(row.email.as_deref())?,
                email_proven: row.email_proven,
                phone: Phone::new(&row.phone).map_err(corrupt)?,
                phone_proven: row.phone_proven,
                owner: row.owner,
                joined_on: joined_on(row.joined_at),
            })
        })
        .collect()
}

pub async fn find_companies(
    pool: &PgPool,
    ids: &[Uuid],
) -> Result<Vec<CompanySummary>, RepositoryError> {
    let rows: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, name, document, kind FROM party.companies
         WHERE id = ANY($1) AND deleted_at IS NULL",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|(id, name, document, kind)| {
            Ok(CompanySummary {
                id,
                name,
                document: Document::new(&document).map_err(corrupt)?,
                kind: kind.parse::<CompanyKind>().map_err(corrupt)?,
            })
        })
        .collect()
}

pub async fn find_company_links_of_farm(
    pool: &PgPool,
    farm_company_id: Uuid,
) -> Result<Vec<CompanyLinkSummary>, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, String, Uuid, bool)> = sqlx::query_as(
        "SELECT l.id, g.id, g.name, l.partner_id, p.deleted_at IS NOT NULL
         FROM party.company_links l
         JOIN party.companies f ON f.id = l.farm_company_id
         JOIN party.companies g ON g.id = l.grain_merchant_company_id
         JOIN party.partners p ON p.id = l.partner_id
         WHERE l.farm_company_id = $1 AND f.deleted_at IS NULL AND g.deleted_at IS NULL
         ORDER BY l.created_at, l.id",
    )
    .bind(farm_company_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(
                link_id,
                grain_merchant_company_id,
                grain_merchant_name,
                partner_id,
                partner_removed,
            )| {
                CompanyLinkSummary {
                    link_id,
                    grain_merchant_company_id,
                    grain_merchant_name,
                    partner_id,
                    partner_removed,
                }
            },
        )
        .collect())
}

pub async fn find_company_document(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Option<Document>, RepositoryError> {
    let document: Option<String> =
        sqlx::query_scalar("SELECT document FROM party.companies WHERE id = $1")
            .bind(company_id)
            .fetch_optional(pool)
            .await?;

    document
        .map(|value| Document::new(&value).map_err(corrupt))
        .transpose()
}

type UserContactRow = (
    Uuid,
    Option<String>,
    bool,
    String,
    bool,
    bool,
    Option<String>,
);
type ContactsRow = (Uuid, String, Option<String>, bool, String, bool);

pub async fn find_user_by_contact(
    pool: &PgPool,
    contact: &Contact,
) -> Result<Option<UserSummary>, RepositoryError> {
    let (email, phone) = match contact {
        Contact::Email(email) => (Some(email.as_str()), None),
        Contact::Phone(phone) => (None, Some(phone.as_str())),
    };
    let row: Option<UserContactRow> = sqlx::query_as(
        "SELECT id, email, email_proven_at IS NOT NULL, phone, phone_proven_at IS NOT NULL,
                    confirmed_at IS NOT NULL, confirmation_channel
             FROM party.users
             WHERE deleted_at IS NULL AND (email = $1 OR phone = $2)
             ORDER BY phone_proven_at IS NULL, confirmed_at IS NOT NULL,
                      confirmation_channel IS NOT DISTINCT FROM 'email', created_at, id
             LIMIT 1",
    )
    .bind(email)
    .bind(phone)
    .fetch_optional(pool)
    .await?;

    row.map(
        |(id, email, email_proven, phone, phone_proven, confirmed, confirmation_channel)| {
            Ok(UserSummary {
                id,
                email: stored_email(email.as_deref())?,
                email_proven,
                phone: Phone::new(&phone).map_err(corrupt)?,
                phone_proven,
                confirmed,
                confirmation_channel: confirmation_channel
                    .map(|channel| channel.parse::<Channel>())
                    .transpose()
                    .map_err(corrupt)?,
            })
        },
    )
    .transpose()
}

pub async fn find_user_contacts(
    pool: &PgPool,
    ids: &[Uuid],
) -> Result<Vec<UserContact>, RepositoryError> {
    let rows: Vec<ContactsRow> = sqlx::query_as(
        "SELECT id, name, email, email_proven_at IS NOT NULL, phone, phone_proven_at IS NOT NULL
         FROM party.users
         WHERE id = ANY($1) AND deleted_at IS NULL",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(
            |(user_id, name, email, email_proven, phone, phone_proven)| {
                Ok(UserContact {
                    user_id,
                    name,
                    email: stored_email(email.as_deref())?,
                    email_proven,
                    phone: Phone::new(&phone).map_err(corrupt)?,
                    phone_proven,
                })
            },
        )
        .collect()
}

pub async fn find_owner_contacts(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<UserContact>, RepositoryError> {
    let rows: Vec<ContactsRow> = sqlx::query_as(
        "SELECT u.id, u.name, u.email, u.email_proven_at IS NOT NULL, u.phone,
                u.phone_proven_at IS NOT NULL
         FROM party.members m
         JOIN party.users u ON u.id = m.user_id
         WHERE m.company_id = $1 AND m.role = 'owner'
           AND m.deleted_at IS NULL AND u.deleted_at IS NULL
         ORDER BY m.created_at, m.id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(
            |(user_id, name, email, email_proven, phone, phone_proven)| {
                Ok(UserContact {
                    user_id,
                    name,
                    email: stored_email(email.as_deref())?,
                    email_proven,
                    phone: Phone::new(&phone).map_err(corrupt)?,
                    phone_proven,
                })
            },
        )
        .collect()
}

pub async fn find_current_member_ids(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT m.user_id
         FROM party.members m
         JOIN party.users u ON u.id = m.user_id
         WHERE m.company_id = $1 AND m.deleted_at IS NULL AND u.deleted_at IS NULL
         ORDER BY m.created_at, m.id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?)
}

pub async fn count_owners(pool: &PgPool, company_id: Uuid) -> Result<u32, RepositoryError> {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*)
         FROM party.members m
         JOIN party.users u ON u.id = m.user_id
         WHERE m.company_id = $1 AND m.role = 'owner'
           AND m.deleted_at IS NULL AND u.deleted_at IS NULL",
    )
    .bind(company_id)
    .fetch_one(pool)
    .await?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::ActionPerformed;
    use shared_kernel::value_objects::{Address, Email, PartnerType};

    use super::*;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::partner_repository::PartnerRepository;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{
        ana, anonymous, bruno, company_owned_by, confirmed_user, jose, partner, permissions,
        unconfirmed_user,
    };
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::user::User;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::partner_repository::PgPartnerRepository;
    use crate::infra::database::testing::migrate;
    use crate::infra::database::user_repository::PgUserRepository;

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.test", "test", id)
    }

    struct Fixture {
        owner: User,
        ana: User,
        company: Company,
    }

    async fn fixture(pool: &PgPool) -> Fixture {
        let (owner, ana) = (bruno(), ana());
        let users = PgUserRepository::new(pool.clone());
        for user in [&owner, &ana] {
            users.register(user, &action(user.id()), &[]).await.unwrap();
        }
        let mut company = company_owned_by(owner.id());
        company
            .add_member(ana.id(), Role::Restricted, permissions(&["ticket:read"]))
            .unwrap();
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        Fixture {
            owner,
            ana,
            company,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn find_membership_gives_the_role_permissions_and_kind(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;

        let restricted = find_membership(&pool, f.company.id(), f.ana.id())
            .await
            .unwrap()
            .unwrap();
        let owner = find_membership(&pool, f.company.id(), f.owner.id())
            .await
            .unwrap()
            .unwrap();
        let stranger = find_membership(&pool, f.company.id(), Uuid::now_v7())
            .await
            .unwrap();

        assert!(!restricted.owner);
        assert_eq!(
            restricted.permissions,
            BTreeSet::from(["ticket:read".to_string()])
        );
        assert_eq!(restricted.company_kind, CompanyKind::GrainMerchant);
        assert!(owner.owner);
        assert!(owner.permissions.is_empty());
        assert_eq!(stranger, None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_company_has_no_membership_nor_contacts(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut company = repository
            .find_by_id(f.company.id())
            .await
            .unwrap()
            .unwrap();
        company.remove();
        repository
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();

        assert_eq!(
            find_membership(&pool, f.company.id(), f.owner.id())
                .await
                .unwrap(),
            None
        );
        assert!(
            find_member_contacts(&pool, f.company.id())
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            find_companies(&pool, &[f.company.id()])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_assistant_companies_lists_the_users_current_companies_by_name(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let companies = PgCompanyRepository::new(pool.clone());
        let mut enabled = Company::new(
            "Agro Alfa",
            Document::new("39053344705").unwrap(),
            CompanyKind::Farm,
            f.owner.id(),
        )
        .unwrap();
        enabled
            .add_member(f.ana.id(), Role::Restricted, permissions(&[]))
            .unwrap();
        companies
            .register(&enabled, &action(enabled.id()))
            .await
            .unwrap();
        let mut stored = companies.find_by_id(enabled.id()).await.unwrap().unwrap();
        stored.set_assistant_enabled(true);
        companies
            .save(&stored, &action(stored.id()), &[])
            .await
            .unwrap();
        let mut left = Company::new(
            "Agro Beta",
            Document::new("12345678909").unwrap(),
            CompanyKind::Farm,
            f.owner.id(),
        )
        .unwrap();
        let left_member = left
            .add_member(f.ana.id(), Role::Restricted, permissions(&[]))
            .unwrap()
            .id();
        left.remove_member(left_member).unwrap();
        companies.register(&left, &action(left.id())).await.unwrap();
        let mut removed = Company::new(
            "Agro Gama",
            Document::new("52998224725").unwrap(),
            CompanyKind::Farm,
            f.ana.id(),
        )
        .unwrap();
        removed.remove();
        companies
            .register(&removed, &action(removed.id()))
            .await
            .unwrap();

        let ana = find_assistant_companies(&pool, f.ana.id()).await.unwrap();
        let owner = find_assistant_companies(&pool, f.owner.id()).await.unwrap();

        assert_eq!(
            ana,
            [
                AssistantCompany {
                    company_id: enabled.id(),
                    name: "Agro Alfa".to_string(),
                    owner: false,
                    assistant_enabled: true,
                },
                AssistantCompany {
                    company_id: f.company.id(),
                    name: "Cerealista Boa Safra".to_string(),
                    owner: false,
                    assistant_enabled: false,
                },
            ]
        );
        assert_eq!(
            owner
                .iter()
                .map(|company| (company.name.as_str(), company.owner))
                .collect::<Vec<_>>(),
            [
                ("Agro Alfa", true),
                ("Agro Beta", true),
                ("Cerealista Boa Safra", true)
            ]
        );
        assert!(
            find_assistant_companies(&pool, Uuid::now_v7())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_current_member_names_answers_for_a_removed_company_and_skips_who_left(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (owner, ana, jose) = (bruno(), ana(), jose());
        let gone = confirmed_user(
            "Dora",
            "dora@example.com",
            "+5514955555555",
            "11222333000181",
        );
        let users = PgUserRepository::new(pool.clone());
        for user in [&owner, &ana, &jose, &gone] {
            users.register(user, &action(user.id()), &[]).await.unwrap();
        }
        let companies = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        let mut add = |user_id: Uuid| {
            company
                .add_member(user_id, Role::Restricted, BTreeSet::new())
                .unwrap()
                .id()
        };
        add(ana.id());
        let left = add(jose.id());
        add(gone.id());
        company.remove_member(left).unwrap();
        company.remove();
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        sqlx::query("UPDATE party.users SET deleted_at = now() WHERE id = $1")
            .bind(gone.id())
            .execute(&pool)
            .await
            .unwrap();

        let members = find_current_member_names(&pool, company.id())
            .await
            .unwrap();
        let elsewhere = find_current_member_names(&pool, Uuid::now_v7())
            .await
            .unwrap();

        let mut names: Vec<(Uuid, String)> = members
            .into_iter()
            .map(|member| (member.user_id, member.name))
            .collect();
        names.sort_by(|a, b| a.1.cmp(&b.1));
        assert_eq!(
            names,
            [
                (ana.id(), "Ana".to_string()),
                (owner.id(), "Bruno".to_string())
            ]
        );
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn find_member_contacts_lists_each_member_with_the_owner_flag(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        for (user_id, joined_at) in [
            (f.owner.id(), "2026-03-02T02:59:59Z"),
            (f.ana.id(), "2026-03-02T03:00:00Z"),
        ] {
            sqlx::query(
                "UPDATE party.members SET created_at = $2::timestamptz
                 WHERE user_id = $1 AND company_id = $3",
            )
            .bind(user_id)
            .bind(joined_at)
            .bind(f.company.id())
            .execute(&pool)
            .await
            .unwrap();
        }

        let contacts = find_member_contacts(&pool, f.company.id()).await.unwrap();

        assert_eq!(
            contacts,
            [
                MemberContact {
                    user_id: f.owner.id(),
                    name: "Bruno".to_string(),
                    email: f.owner.email().cloned(),
                    email_proven: true,
                    phone: f.owner.phone().clone(),
                    phone_proven: true,
                    owner: true,
                    joined_on: "2026-03-01".parse().unwrap(),
                },
                MemberContact {
                    user_id: f.ana.id(),
                    name: "Ana".to_string(),
                    email: f.ana.email().cloned(),
                    email_proven: true,
                    phone: f.ana.phone().clone(),
                    phone_proven: true,
                    owner: false,
                    joined_on: "2026-03-02".parse().unwrap(),
                },
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_companies_gives_the_kind_and_document(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;

        let companies = find_companies(&pool, &[f.company.id(), Uuid::now_v7()])
            .await
            .unwrap();

        assert_eq!(
            companies,
            [CompanySummary {
                id: f.company.id(),
                name: "Cerealista Boa Safra".to_string(),
                document: f.company.document().clone(),
                kind: CompanyKind::GrainMerchant,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac32_the_contacts_tell_which_of_the_email_and_the_phone_are_proven(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgUserRepository::new(pool.clone());
        let mut by_email = unconfirmed_user(
            "Maria",
            "maria@example.com",
            "+5514988887777",
            "39053344705",
        );
        let mut by_whatsapp = unconfirmed_user(
            "Pedro",
            "pedro@example.com",
            "+5514977776666",
            "11144477735",
        );
        for user in [&by_email, &by_whatsapp] {
            repository
                .register(user, &action(user.id()), &[])
                .await
                .unwrap();
        }
        by_email.confirm(chrono::Utc::now(), Some(Channel::Email));
        by_whatsapp.confirm(chrono::Utc::now(), Some(Channel::WhatsApp));
        for user in [&by_email, &by_whatsapp] {
            repository
                .confirm(
                    user,
                    &action(user.id()),
                    &shared_kernel::events::InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "party.test",
                    },
                    &[],
                )
                .await
                .unwrap();
        }

        let contacts = find_user_contacts(&pool, &[by_email.id(), by_whatsapp.id()])
            .await
            .unwrap();

        let flags = |id: Uuid| {
            contacts
                .iter()
                .find(|contact| contact.user_id == id)
                .map(|contact| (contact.email_proven, contact.phone_proven))
        };
        assert_eq!(flags(by_email.id()), Some((true, false)));
        assert_eq!(flags(by_whatsapp.id()), Some((false, true)));
    }

    #[sqlx::test(migrations = false)]
    async fn find_user_by_contact_finds_by_email_or_phone_and_tells_if_confirmed(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let pending = unconfirmed_user("Dora", "dora@example.com", "+5514955555555", "39053344705");
        PgUserRepository::new(pool.clone())
            .register(&pending, &action(pending.id()), &[])
            .await
            .unwrap();

        let by_email = find_user_by_contact(&pool, &Contact::Email(f.ana.email().unwrap().clone()))
            .await
            .unwrap()
            .unwrap();
        let by_phone = find_user_by_contact(&pool, &Contact::Phone(pending.phone().clone()))
            .await
            .unwrap()
            .unwrap();
        let unknown = find_user_by_contact(
            &pool,
            &Contact::Email(Email::new("nobody@example.com").unwrap()),
        )
        .await
        .unwrap();

        assert_eq!(by_email.id, f.ana.id());
        assert!(by_email.confirmed);
        assert!(by_email.email_proven);
        assert!(by_email.phone_proven);
        assert_eq!(by_phone.id, pending.id());
        assert!(!by_phone.confirmed);
        assert!(!by_phone.email_proven);
        assert!(!by_phone.phone_proven);
        assert_eq!(by_phone.confirmation_channel, Some(Channel::Email));
        assert_eq!(unknown, None);
    }

    #[sqlx::test(migrations = false)]
    async fn find_user_contacts_skips_unknown_ids(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;

        let contacts = find_user_contacts(&pool, &[f.ana.id(), Uuid::now_v7()])
            .await
            .unwrap();

        assert_eq!(
            contacts,
            [UserContact {
                user_id: f.ana.id(),
                name: "Ana".to_string(),
                email: f.ana.email().cloned(),
                email_proven: true,
                phone: f.ana.phone().clone(),
                phone_proven: true,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_partners_by_document_matches_exactly_within_the_company(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let other = Company::new(
            "Outra",
            Document::new("12ABC34501DE35").unwrap(),
            CompanyKind::Farm,
            f.ana.id(),
        )
        .unwrap();
        PgCompanyRepository::new(pool.clone())
            .register(&other, &action(other.id()))
            .await
            .unwrap();
        let repository = PgPartnerRepository::new(pool.clone());
        let cnpj = partner(f.company.id(), "Acme", "12ABC34501DE35");
        let cpf = partner(f.company.id(), "João", "52998224725");
        let branch = partner(f.company.id(), "Acme Filial", "12ABC345000269");
        let foreign = partner(other.id(), "Acme Outra", "12ABC34501DE35");
        for partner in [&cnpj, &cpf, &branch, &foreign] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }
        let wanted = [
            Document::new("12.ABC.345/01DE-35").unwrap(),
            Document::new("529.982.247-25").unwrap(),
            Document::new("11144477735").unwrap(),
        ];

        let found = find_partners_by_document(&pool, f.company.id(), &wanted)
            .await
            .unwrap();
        let elsewhere = find_partners_by_document(&pool, other.id(), &wanted[1..])
            .await
            .unwrap();
        let none = find_partners_by_document(&pool, f.company.id(), &[])
            .await
            .unwrap();

        assert_eq!(
            found,
            [
                PartnerRef {
                    id: cnpj.id(),
                    name: "Acme".to_string(),
                    document: wanted[0].clone(),
                    removed: false,
                },
                PartnerRef {
                    id: cpf.id(),
                    name: "João".to_string(),
                    document: wanted[1].clone(),
                    removed: false,
                },
            ]
        );
        assert!(elsewhere.is_empty());
        assert!(none.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn find_partners_by_document_lists_the_live_partner_then_removed_ones_newest_first(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut first = partner(f.company.id(), "Antigo", "52998224725");
        let mut second = partner(f.company.id(), "Recente", "52998224725");
        for (partner, at) in [
            (&mut first, "2026-01-01T00:00:00Z"),
            (&mut second, "2026-02-01T00:00:00Z"),
        ] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
            partner.remove();
            repository
                .save(partner, partner.document(), &action(partner.id()))
                .await
                .unwrap();
            sqlx::query("UPDATE party.partners SET deleted_at = $2 WHERE id = $1")
                .bind(partner.id())
                .bind(at.parse::<chrono::DateTime<chrono::Utc>>().unwrap())
                .execute(&pool)
                .await
                .unwrap();
        }
        let live = partner(f.company.id(), "Atual", "52998224725");
        repository
            .register(&live, &action(live.id()))
            .await
            .unwrap();
        let wanted = [Document::new("52998224725").unwrap()];

        let found = find_partners_by_document(&pool, f.company.id(), &wanted)
            .await
            .unwrap();

        let order: Vec<(Uuid, bool)> = found.iter().map(|p| (p.id, p.removed)).collect();
        assert_eq!(
            order,
            [(live.id(), false), (second.id(), true), (first.id(), true)]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_partners_by_document_finds_a_partner_that_was_only_removed(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut gone = partner(f.company.id(), "Maria", "11144477735");
        repository
            .register(&gone, &action(gone.id()))
            .await
            .unwrap();
        gone.remove();
        repository
            .save(&gone, gone.document(), &action(gone.id()))
            .await
            .unwrap();

        let found = find_partners_by_document(
            &pool,
            f.company.id(),
            &[Document::new("111.444.777-35").unwrap()],
        )
        .await
        .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, gone.id());
        assert!(found[0].removed);
    }

    /// A customer with two CNPJs, as the fiscal documents' API leaves him.
    async fn with_two_cnpjs(
        pool: &PgPool,
        company_id: Uuid,
        name: &str,
        [first, second]: [&str; 2],
    ) -> Uuid {
        let id = registered(pool, company_id, name, first).await;
        fiscal_document(pool, company_id, id, second).await;
        sqlx::query("UPDATE party.partners SET document = NULL WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
        id
    }

    async fn remove_document(pool: &PgPool, partner_id: Uuid, document: &str) {
        sqlx::query(
            "UPDATE party.partner_documents SET removed_at = now()
             WHERE partner_id = $1 AND document = $2",
        )
        .bind(partner_id)
        .bind(document)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn document_address(pool: &PgPool, partner_id: Uuid, document: &str) {
        sqlx::query(
            "INSERT INTO party.partner_document_addresses
               (document_id, company_id, street, number, district, city, city_code, state, zip)
             SELECT id, company_id, 'Rua A', '10', 'Centro', 'Bauru', '3506003', 'SP', '17010000'
             FROM party.partner_documents WHERE partner_id = $1 AND document = $2",
        )
        .bind(partner_id)
        .bind(document)
        .execute(pool)
        .await
        .unwrap();
    }

    fn cnpjs(documents: &[&str]) -> Vec<Document> {
        documents
            .iter()
            .map(|document| Document::new(document).unwrap())
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn find_partners_by_document_finds_a_customer_by_any_of_his_active_cnpjs(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let other = Company::new(
            "Outra",
            Document::new("11222333000262").unwrap(),
            CompanyKind::GrainMerchant,
            f.ana.id(),
        )
        .unwrap();
        PgCompanyRepository::new(pool.clone())
            .register(&other, &action(other.id()))
            .await
            .unwrap();
        let company = f.company.id();
        let customer = with_two_cnpjs(
            &pool,
            company,
            "Cerealista Exemplo",
            ["11444777000161", "11444777000242"],
        )
        .await;
        fiscal_document(&pool, company, customer, "11444777000323").await;
        remove_document(&pool, customer, "11444777000323").await;
        let elsewhere = registered(&pool, other.id(), "De fora", "11444777000242").await;
        let wanted = cnpjs(&["11444777000161", "11444777000242", "11444777000323"]);

        let found = find_partners_by_document(&pool, company, &wanted)
            .await
            .unwrap();
        let foreign = find_partners_by_document(&pool, other.id(), &wanted)
            .await
            .unwrap();

        let of = |document: &Document| PartnerRef {
            id: customer,
            name: "Cerealista Exemplo".to_string(),
            document: document.clone(),
            removed: false,
        };
        assert_eq!(found, [of(&wanted[0]), of(&wanted[1])]);
        assert_eq!(foreign.len(), 1);
        assert_eq!(foreign[0].id, elsewhere);
    }

    #[sqlx::test(migrations = false)]
    async fn find_partners_by_document_finds_a_removed_customer_by_the_cnpjs_he_left_with(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let company = f.company.id();
        let gone = with_two_cnpjs(
            &pool,
            company,
            "Cerealista Exemplo",
            ["11444777000161", "11444777000242"],
        )
        .await;
        fiscal_document(&pool, company, gone, "11444777000323").await;
        remove_document(&pool, gone, "11444777000323").await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut removed = repository.find_by_id(company, gone).await.unwrap().unwrap();
        removed.remove();
        repository
            .save(&removed, removed.document(), &action(gone))
            .await
            .unwrap();
        let live = registered(&pool, company, "Atual", "11444777000161").await;

        let found = find_partners_by_document(
            &pool,
            company,
            &cnpjs(&["11444777000161", "11444777000242", "11444777000323"]),
        )
        .await
        .unwrap();

        let order: Vec<(Uuid, &str, bool)> = found
            .iter()
            .map(|p| (p.id, p.document.as_str(), p.removed))
            .collect();
        assert_eq!(
            order,
            [
                (live, "11444777000161", false),
                (gone, "11444777000161", true),
                (gone, "11444777000242", true),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_employee_partners_gives_every_cnpj_of_who_has_several(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let company = f.company.id();
        let several =
            with_two_cnpjs(&pool, company, "João", ["11444777000161", "11444777000242"]).await;
        fiscal_document(&pool, company, several, "11444777000323").await;
        remove_document(&pool, several, "11444777000323").await;
        let expected = ["11444777000161", "11444777000242"].map(|document| EmployeePartner {
            id: several,
            name: "João".to_string(),
            document: Some(document.to_string()),
        });

        let current = find_employee_partners(&pool, company, &[several])
            .await
            .unwrap();
        let repository = PgPartnerRepository::new(pool.clone());
        let mut removed = repository
            .find_by_id(company, several)
            .await
            .unwrap()
            .unwrap();
        removed.remove();
        repository
            .save(&removed, removed.document(), &action(several))
            .await
            .unwrap();
        let after = find_employee_partners(&pool, company, &[several])
            .await
            .unwrap();

        assert_eq!(current, expected);
        assert_eq!(after, expected);
    }

    #[sqlx::test(migrations = false)]
    async fn find_removed_employee_documents_leaves_out_what_a_partner_or_the_company_has(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let company = f.company.id();
        let jose =
            with_two_cnpjs(&pool, company, "José", ["11444777000161", "11444777000242"]).await;
        let own = f.company.document().as_str();
        for document in ["11444777000323", own] {
            fiscal_document(&pool, company, jose, document).await;
        }
        for document in ["11444777000161", "11444777000323", own] {
            remove_document(&pool, jose, document).await;
        }
        registered(&pool, company, "Loja Exemplo", "11444777000323").await;

        let found = find_removed_employee_documents(&pool, company, &[jose])
            .await
            .unwrap();
        let elsewhere = find_removed_employee_documents(&pool, Uuid::now_v7(), &[jose])
            .await
            .unwrap();
        let repository = PgPartnerRepository::new(pool.clone());
        let mut removed = repository.find_by_id(company, jose).await.unwrap().unwrap();
        removed.remove();
        repository
            .save(&removed, removed.document(), &action(jose))
            .await
            .unwrap();
        let after_he_left = find_removed_employee_documents(&pool, company, &[jose])
            .await
            .unwrap();

        let expected = [EmployeePartner {
            id: jose,
            name: "José".to_string(),
            document: Some("11444777000161".to_string()),
        }];
        assert_eq!(found, expected);
        assert!(elsewhere.is_empty());
        assert_eq!(after_he_left, expected);
    }

    fn seen(documents: &[FiscalDocument]) -> Vec<(Uuid, &str, Option<&str>, bool)> {
        documents
            .iter()
            .map(|found| {
                (
                    found.partner_id,
                    found.document.as_str(),
                    found.address.as_ref().map(Address::city),
                    found.removed,
                )
            })
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn find_fiscal_documents_gives_each_document_with_its_own_address(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let company = f.company.id();
        let customer = with_two_cnpjs(
            &pool,
            company,
            "Cerealista Exemplo",
            ["11444777000161", "11444777000242"],
        )
        .await;
        address_row(&pool, customer, "75901000", "GO").await;
        document_address(&pool, customer, "11444777000161").await;
        let single = registered(&pool, company, "João", "52998224725").await;
        let ids = [customer, single];

        let before = find_fiscal_documents(&pool, company, &ids).await.unwrap();
        remove_document(&pool, customer, "11444777000161").await;
        let after = find_fiscal_documents(&pool, company, &ids).await.unwrap();

        assert_eq!(
            seen(&before),
            [
                (customer, "11444777000161", Some("Bauru"), false),
                (customer, "11444777000242", None, false),
                (single, "52998224725", None, false),
            ]
        );
        assert_eq!(
            seen(&after),
            [
                (customer, "11444777000161", Some("Bauru"), true),
                (customer, "11444777000242", None, false),
                (single, "52998224725", None, false),
            ]
        );
        for (company, ids) in [(Uuid::now_v7(), &ids[..]), (company, &ids[..0])] {
            assert!(
                find_fiscal_documents(&pool, company, ids)
                    .await
                    .unwrap()
                    .is_empty()
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_document_takes_the_customers_address_only_when_he_never_had_another(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let company = f.company.id();
        let id = registered(&pool, company, "Cerealista Exemplo", "11444777000161").await;
        address_row(&pool, id, "75901000", "GO").await;

        let only = find_fiscal_documents(&pool, company, &[id]).await.unwrap();
        fiscal_document(&pool, company, id, "11444777000242").await;
        remove_document(&pool, id, "11444777000242").await;
        let one_left = find_fiscal_documents(&pool, company, &[id]).await.unwrap();

        assert_eq!(
            seen(&only),
            [(id, "11444777000161", Some("Rio Verde"), false)]
        );
        assert_eq!(
            seen(&one_left),
            [
                (id, "11444777000161", None, false),
                (id, "11444777000242", None, true),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_customer_left_with_one_cnpj_never_prints_the_address_of_a_removed_one(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let company = f.company.id();
        let left = with_two_cnpjs(
            &pool,
            company,
            "Cerealista Exemplo",
            ["11444777000161", "11444777000242"],
        )
        .await;
        address_row(&pool, left, "75901000", "GO").await;
        remove_document(&pool, left, "11444777000161").await;
        sqlx::query("UPDATE party.partners SET document = '11444777000242' WHERE id = $1")
            .bind(left)
            .execute(&pool)
            .await
            .unwrap();
        let only = registered(&pool, company, "João", "52998224725").await;
        address_row(&pool, only, "75901000", "GO").await;

        let found = find_partners_for_print(&pool, company, &[left, only])
            .await
            .unwrap();
        document_address(&pool, left, "11444777000242").await;
        let with_its_own = find_partners_for_print(&pool, company, &[left])
            .await
            .unwrap();

        let of = |id: Uuid| found.iter().find(|partner| partner.id == id).unwrap();
        assert_eq!(
            of(left).document.as_ref().unwrap().as_str(),
            "11444777000242"
        );
        assert_eq!(of(left).address, None);
        assert!(of(only).address.is_some());
        assert!(with_its_own[0].address.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn find_employee_partners_includes_removed_and_former_ones_of_the_company_only(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut active = partner(f.company.id(), "João", "52998224725");
        let mut removed = partner(f.company.id(), "Maria", "11144477735");
        let producer = partner(f.company.id(), "Pedro", "39053344705");
        for employee in [&mut active, &mut removed] {
            employee
                .change_types(vec![PartnerType::Producer, PartnerType::Employee])
                .unwrap();
        }
        for partner in [&active, &removed, &producer] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }
        removed.remove();
        repository
            .save(&removed, removed.document(), &action(removed.id()))
            .await
            .unwrap();

        let mut found = find_employee_partners(&pool, f.company.id(), &[])
            .await
            .unwrap();
        found.sort_by(|a, b| a.name.cmp(&b.name));
        let with_former = find_employee_partners(&pool, f.company.id(), &[producer.id()])
            .await
            .unwrap();
        let elsewhere = find_employee_partners(&pool, Uuid::now_v7(), &[producer.id()])
            .await
            .unwrap();

        assert_eq!(
            found,
            [
                EmployeePartner {
                    id: active.id(),
                    name: "João".to_string(),
                    document: Some("52998224725".to_string()),
                },
                EmployeePartner {
                    id: removed.id(),
                    name: "Maria".to_string(),
                    document: Some("11144477735".to_string()),
                },
            ]
        );
        assert_eq!(with_former.len(), 3);
        assert!(
            with_former
                .iter()
                .any(|partner| partner.id == producer.id())
        );
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn find_partner_namesakes_gives_live_homonyms_and_longer_names(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let employee = partner(f.company.id(), "José da Silva", "52998224725");
        let homonym = partner(f.company.id(), "JOSE  DA SILVA", "11144477735");
        let longer = partner(f.company.id(), "José da Silva Filho", "39053344705");
        let another = partner(f.company.id(), "Maria José da Silveira", "12345678909");
        let mut removed = partner(f.company.id(), "José da Silva Neto", "98765432100");
        for partner in [&employee, &homonym, &longer, &another, &removed] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }
        removed.remove();
        repository
            .save(&removed, removed.document(), &action(removed.id()))
            .await
            .unwrap();

        let found = find_partner_namesakes(&pool, f.company.id(), &[employee.id()])
            .await
            .unwrap();
        let elsewhere = find_partner_namesakes(&pool, Uuid::now_v7(), &[employee.id()])
            .await
            .unwrap();

        let mut found: Vec<String> = found
            .iter()
            .map(|name| normalize_for_search(name))
            .collect();
        found.sort();
        assert_eq!(found, ["jose da silva", "jose da silva filho"]);
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn find_partner_namesakes_gives_none_when_the_search_takes_too_long(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let employee = partner(f.company.id(), "José da Silva", "52998224725");
        let homonym = partner(f.company.id(), "José da Silva", "11144477735");
        for partner in [&employee, &homonym] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }
        let ids = [employee.id()];
        let mut busy = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE party.partners IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *busy)
            .await
            .unwrap();

        let cut = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            find_partner_namesakes(&pool, f.company.id(), &ids),
        )
        .await;
        busy.rollback().await.unwrap();
        let found = find_partner_namesakes(&pool, f.company.id(), &ids)
            .await
            .unwrap();

        assert!(cut.unwrap().unwrap().is_empty());
        assert_eq!(found, ["José da Silva"]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_search_for_namesakes_without_a_turn_gives_none(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let employee = partner(f.company.id(), "José da Silva", "52998224725");
        let homonym = partner(f.company.id(), "José da Silva", "11144477735");
        for partner in [&employee, &homonym] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }
        let ids = [employee.id()];
        let turns = Semaphore::new(1);
        let taken = turns.acquire().await.unwrap();

        let waited = namesakes_in_turn(&pool, f.company.id(), &ids, &turns)
            .await
            .unwrap();
        drop(taken);
        let found = namesakes_in_turn(&pool, f.company.id(), &ids, &turns)
            .await
            .unwrap();

        assert!(waited.is_empty());
        assert_eq!(found, ["José da Silva"]);
        assert_eq!(turns.available_permits(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn find_partners_and_details_ignore_removed_and_other_companies(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let active = partner(f.company.id(), "João", "52998224725");
        let mut removed = partner(f.company.id(), "Maria", "11144477735");
        for partner in [&active, &removed] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }
        removed.remove();
        repository
            .save(&removed, removed.document(), &action(removed.id()))
            .await
            .unwrap();
        let ids = [active.id(), removed.id()];

        let summaries = find_partners(&pool, f.company.id(), &ids).await.unwrap();
        let details = find_partner_details(&pool, f.company.id(), &ids)
            .await
            .unwrap();
        let elsewhere = find_partners(&pool, Uuid::now_v7(), &ids).await.unwrap();

        assert_eq!(
            summaries,
            [PartnerSummary {
                id: active.id(),
                name: "João".to_string(),
                types: vec![PartnerType::Producer],
            }]
        );
        assert_eq!(
            details,
            [PartnerDetails {
                id: active.id(),
                name: "João".to_string(),
                document: active.document().cloned(),
                state_registration: None,
                address: None,
            }]
        );
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn find_company_document_finds_a_removed_company_but_not_a_purged_one(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let active = find_company_document(&pool, f.company.id()).await.unwrap();
        let mut company = repository
            .find_by_id(f.company.id())
            .await
            .unwrap()
            .unwrap();
        company.remove();
        repository
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();
        let removed = find_company_document(&pool, f.company.id()).await.unwrap();
        let stored = repository.find_any(f.company.id()).await.unwrap().unwrap();
        repository
            .purge(
                &stored,
                &action(company.id()),
                &[],
                &shared_kernel::events::InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "party.test",
                },
            )
            .await
            .unwrap();

        let purged = find_company_document(&pool, f.company.id()).await.unwrap();
        let unknown = find_company_document(&pool, Uuid::now_v7()).await.unwrap();

        assert_eq!(active.as_ref(), Some(f.company.document()));
        assert_eq!(removed.as_ref(), Some(f.company.document()));
        assert_eq!(purged, None);
        assert_eq!(unknown, None);
    }

    #[sqlx::test(migrations = false)]
    async fn find_owner_contacts_gives_the_owners_of_a_company_even_removed(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let mut company = repository
            .find_by_id(f.company.id())
            .await
            .unwrap()
            .unwrap();
        company.remove();
        repository
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();

        let owners = find_owner_contacts(&pool, f.company.id()).await.unwrap();
        let elsewhere = find_owner_contacts(&pool, Uuid::now_v7()).await.unwrap();

        assert_eq!(
            owners,
            [UserContact {
                user_id: f.owner.id(),
                name: "Bruno".to_string(),
                email: f.owner.email().cloned(),
                email_proven: true,
                phone: f.owner.phone().clone(),
                phone_proven: true,
            }]
        );
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn find_owner_contacts_gives_only_the_active_owners_of_users_not_removed(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let users = PgUserRepository::new(pool.clone());
        let carla = crate::application::usecases::fixtures::confirmed_user(
            "Carla",
            "carla@example.com",
            "+5514977777777",
            "12345678909",
        );
        let dora = crate::application::usecases::fixtures::confirmed_user(
            "Dora",
            "dora@example.com",
            "+5514955555555",
            "39053344705",
        );
        let eva = crate::application::usecases::fixtures::confirmed_user(
            "Eva",
            "eva@example.com",
            "+5514944444444",
            "98765432100",
        );
        for user in [&carla, &dora, &eva] {
            users.register(user, &action(user.id()), &[]).await.unwrap();
        }
        let repository = PgCompanyRepository::new(pool.clone());
        let mut company = repository
            .find_by_id(f.company.id())
            .await
            .unwrap()
            .unwrap();
        let left = company
            .add_member(carla.id(), Role::Owner, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(left).unwrap();
        company
            .add_member(dora.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        company
            .add_member(eva.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        repository
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();
        sqlx::query("UPDATE party.users SET deleted_at = now() WHERE id = $1")
            .bind(dora.id())
            .execute(&pool)
            .await
            .unwrap();
        let elsewhere = Company::new(
            "Fazenda",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            f.ana.id(),
        )
        .unwrap();
        repository
            .register(&elsewhere, &action(elsewhere.id()))
            .await
            .unwrap();

        let owners = find_owner_contacts(&pool, f.company.id()).await.unwrap();
        let others = find_owner_contacts(&pool, elsewhere.id()).await.unwrap();

        assert_eq!(
            owners.iter().map(|owner| owner.user_id).collect::<Vec<_>>(),
            [f.owner.id(), eva.id()]
        );
        assert_eq!(owners[1].name, "Eva");
        assert_eq!(
            owners[1].email.as_ref().unwrap().as_str(),
            "eva@example.com"
        );
        assert_eq!(
            others.iter().map(|owner| owner.user_id).collect::<Vec<_>>(),
            [f.ana.id()]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_current_member_ids_gives_the_current_members_even_of_a_removed_company(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (owner, ana, jose) = (bruno(), ana(), jose());
        let gone = confirmed_user(
            "Dora",
            "dora@example.com",
            "+5514955555555",
            "11222333000181",
        );
        let users = PgUserRepository::new(pool.clone());
        for user in [&owner, &ana, &jose, &gone] {
            users.register(user, &action(user.id()), &[]).await.unwrap();
        }
        let companies = PgCompanyRepository::new(pool.clone());
        let mut company = company_owned_by(owner.id());
        let mut add = |user_id: Uuid| {
            company
                .add_member(user_id, Role::Restricted, BTreeSet::new())
                .unwrap()
                .id()
        };
        add(ana.id());
        let left = add(jose.id());
        add(gone.id());
        company.remove_member(left).unwrap();
        company.remove();
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        sqlx::query("UPDATE party.users SET deleted_at = now() WHERE id = $1")
            .bind(gone.id())
            .execute(&pool)
            .await
            .unwrap();
        let elsewhere = Company::new(
            "Fazenda",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            jose.id(),
        )
        .unwrap();
        companies
            .register(&elsewhere, &action(elsewhere.id()))
            .await
            .unwrap();

        let current = find_current_member_ids(&pool, company.id()).await.unwrap();
        let others = find_current_member_ids(&pool, elsewhere.id())
            .await
            .unwrap();

        assert_eq!(
            current.into_iter().collect::<BTreeSet<_>>(),
            BTreeSet::from([owner.id(), ana.id()])
        );
        assert_eq!(others, [jose.id()]);
        assert!(
            find_member_contacts(&pool, company.id())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_member_people_names_who_left_only_in_the_company_they_left(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let jose = jose();
        PgUserRepository::new(pool.clone())
            .register(&jose, &action(jose.id()), &[])
            .await
            .unwrap();
        let companies = PgCompanyRepository::new(pool.clone());
        let elsewhere = Company::new(
            "Fazenda",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            jose.id(),
        )
        .unwrap();
        companies
            .register(&elsewhere, &action(elsewhere.id()))
            .await
            .unwrap();
        let ids = [f.owner.id(), f.ana.id(), jose.id(), Uuid::now_v7()];
        let person = |user: &User, name: &str, current: bool| MemberPerson {
            user_id: user.id(),
            name: name.to_string(),
            current,
        };
        let sorted = |mut people: Vec<MemberPerson>| {
            people.sort_by_key(|person| person.user_id);
            people
        };

        let mut company = companies.find_by_id(f.company.id()).await.unwrap().unwrap();
        company.remove_member_of(f.ana.id()).unwrap();
        companies
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();
        assert_eq!(
            find_member_people(&pool, company.id(), &ids).await.unwrap(),
            sorted(vec![
                person(&f.owner, "Bruno", true),
                person(&f.ana, "Ana", false)
            ])
        );
        assert!(
            find_member_people(&pool, elsewhere.id(), &[f.owner.id(), f.ana.id()])
                .await
                .unwrap()
                .is_empty()
        );

        let mut company = companies.find_by_id(f.company.id()).await.unwrap().unwrap();
        company
            .add_member(f.ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        companies
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();
        assert_eq!(
            find_member_people(&pool, company.id(), &[f.ana.id()])
                .await
                .unwrap(),
            [person(&f.ana, "Ana", true)]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_member_people_names_as_former_who_came_back_and_had_the_newer_membership_purged(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let companies = PgCompanyRepository::new(pool.clone());
        let mut company = companies.find_by_id(f.company.id()).await.unwrap().unwrap();
        company.remove_member_of(f.ana.id()).unwrap();
        companies
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();
        let mut company = companies.find_by_id(f.company.id()).await.unwrap().unwrap();
        let newer = company
            .add_member(f.ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        companies
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();

        let mut company = companies.find_by_id(f.company.id()).await.unwrap().unwrap();
        company.purge_member(newer, Utc::now()).unwrap();
        companies
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();

        assert_eq!(
            find_member_people(&pool, company.id(), &[f.ana.id()])
                .await
                .unwrap(),
            [MemberPerson {
                user_id: f.ana.id(),
                name: "Ana".to_string(),
                current: false,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_member_people_never_names_a_purged_or_removed_account(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let companies = PgCompanyRepository::new(pool.clone());
        let mut company = companies.find_by_id(f.company.id()).await.unwrap().unwrap();
        company.remove_member_of(f.ana.id()).unwrap();
        companies
            .save(&company, &action(company.id()), &[])
            .await
            .unwrap();
        let ids = [f.ana.id()];
        assert_eq!(
            find_member_people(&pool, company.id(), &ids)
                .await
                .unwrap()
                .len(),
            1
        );

        sqlx::query("UPDATE party.users SET deleted_at = now() WHERE id = $1")
            .bind(f.ana.id())
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            find_member_people(&pool, company.id(), &ids)
                .await
                .unwrap()
                .is_empty()
        );

        sqlx::query("UPDATE party.users SET deleted_at = NULL WHERE id = $1")
            .bind(f.ana.id())
            .execute(&pool)
            .await
            .unwrap();
        let mut company = companies.find_by_id(f.company.id()).await.unwrap().unwrap();
        company.purge_members_of(f.ana.id()).unwrap();
        PgUserRepository::new(pool.clone())
            .purge(&f.ana, &[company], &action(f.ana.id()), &[])
            .await
            .unwrap();
        assert!(
            find_member_people(&pool, f.company.id(), &ids)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn count_owners_counts_an_owner_whose_stored_contact_is_invalid(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        sqlx::query("UPDATE party.users SET email = 'invalid', phone = 'invalid' WHERE id = $1")
            .bind(f.owner.id())
            .execute(&pool)
            .await
            .unwrap();

        assert!(find_owner_contacts(&pool, f.company.id()).await.is_err());
        assert_eq!(count_owners(&pool, f.company.id()).await.unwrap(), 1);
        assert_eq!(count_owners(&pool, Uuid::now_v7()).await.unwrap(), 0);
    }

    #[sqlx::test(migrations = false)]
    async fn find_company_document_answers_only_for_the_company_asked(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let repository = PgCompanyRepository::new(pool.clone());
        let other = Company::new(
            "Fazenda",
            shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            f.owner.id(),
        )
        .unwrap();
        repository
            .register(&other, &action(other.id()))
            .await
            .unwrap();

        let first = find_company_document(&pool, f.company.id()).await.unwrap();
        let second = find_company_document(&pool, other.id()).await.unwrap();

        assert_eq!(first.as_ref(), Some(f.company.document()));
        assert_eq!(second.as_ref(), Some(other.document()));
        assert_ne!(first, second);
    }

    async fn without_document(pool: &PgPool, company_id: Uuid, name: &str) -> Uuid {
        let mut stored = partner(company_id, name, "12345678909");
        stored.change_document(None, None).unwrap();
        stored
            .change_types(vec![PartnerType::Employee, PartnerType::Customer])
            .unwrap();
        PgPartnerRepository::new(pool.clone())
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        stored.id()
    }

    #[sqlx::test(migrations = false)]
    async fn find_partner_details_reads_a_null_document_as_none_beside_a_present_one(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let with = partner(f.company.id(), "João", "52998224725");
        PgPartnerRepository::new(pool.clone())
            .register(&with, &action(with.id()))
            .await
            .unwrap();
        let without = without_document(&pool, f.company.id(), "Sem Documento").await;

        let mut details = find_partner_details(&pool, f.company.id(), &[with.id(), without])
            .await
            .unwrap();
        details.sort_by(|a, b| a.name.cmp(&b.name));

        assert_eq!(details.len(), 2);
        assert_eq!(details[0].document.as_ref(), with.document());
        assert_eq!(details[1].id, without);
        assert_eq!(details[1].document, None);
    }

    #[sqlx::test(migrations = false)]
    async fn find_partner_details_still_refuses_a_corrupt_present_document(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let bad = partner(f.company.id(), "João", "52998224725");
        PgPartnerRepository::new(pool.clone())
            .register(&bad, &action(bad.id()))
            .await
            .unwrap();
        sqlx::query("UPDATE party.partners SET document = '123' WHERE id = $1")
            .bind(bad.id())
            .execute(&pool)
            .await
            .unwrap();

        assert!(
            find_partner_details(&pool, f.company.id(), &[bad.id()])
                .await
                .is_err()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_partner_documents_reads_a_null_document_as_none(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let without = without_document(&pool, f.company.id(), "Sem Documento").await;

        let found = find_partner_documents(&pool, f.company.id(), &[without])
            .await
            .unwrap();

        assert_eq!(
            found,
            [PartnerDocument {
                id: without,
                name: "Sem Documento".to_string(),
                document: None,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn find_employee_partners_reads_a_null_document_as_none(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let without = without_document(&pool, f.company.id(), "Sem Documento").await;

        let found = find_employee_partners(&pool, f.company.id(), &[])
            .await
            .unwrap();

        assert_eq!(
            found,
            [EmployeePartner {
                id: without,
                name: "Sem Documento".to_string(),
                document: None,
            }]
        );
    }

    async fn register_partners(
        pool: &PgPool,
        partners: &[&crate::enterprise::entities::partner::Partner],
    ) {
        let repository = PgPartnerRepository::new(pool.clone());
        for partner in partners {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }
    }

    #[sqlx::test(migrations = false)]
    async fn search_partner_ids_finds_a_name_part_removed_ones_included(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let live = partner(f.company.id(), "João da Silva", "52998224725");
        let mut gone = partner(f.company.id(), "Joana Silveira", "11144477735");
        let other = partner(f.company.id(), "Maria Souza", "12345678909");
        register_partners(&pool, &[&live, &gone, &other]).await;
        gone.remove();
        PgPartnerRepository::new(pool.clone())
            .save(&gone, gone.document(), &action(gone.id()))
            .await
            .unwrap();

        let found = search_partner_ids(&pool, f.company.id(), "SILV", 200)
            .await
            .unwrap();

        assert_eq!(found, [gone.id(), live.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn search_partner_ids_matches_neither_a_document_nor_a_phone(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let joao = partner(f.company.id(), "João", "52998224725");
        register_partners(&pool, &[&joao]).await;

        for term in [
            "52998224725",
            "529.982.247-25",
            "14966666666",
            "+55 14 96666-6666",
        ] {
            let found = search_partner_ids(&pool, f.company.id(), term, 200)
                .await
                .unwrap();
            assert!(found.is_empty(), "{term}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn search_partner_ids_answers_nothing_for_a_blank_or_punctuation_only_term(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let joao = partner(f.company.id(), "João", "52998224725");
        register_partners(&pool, &[&joao]).await;

        for term in ["", "   ", " .-/ ", "%", "_", "\\", "%%__"] {
            let found = search_partner_ids(&pool, f.company.id(), term, 200)
                .await
                .unwrap();
            assert!(found.is_empty(), "{term:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn search_partner_ids_never_treats_percent_or_underscore_as_wildcards(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let joao = partner(f.company.id(), "João", "52998224725");
        register_partners(&pool, &[&joao]).await;

        for term in ["j_ao", "j%a", "jo_o", "o%j"] {
            let found = search_partner_ids(&pool, f.company.id(), term, 200)
                .await
                .unwrap();
            assert!(found.is_empty(), "{term}");
        }
        assert_eq!(contains_pattern("a%b_c\\d"), "%a\\%b\\_c\\\\d%".to_string());
    }

    #[sqlx::test(migrations = false)]
    async fn search_partner_ids_never_returns_another_companys_partner(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let other = Company::new(
            "Outra",
            Document::new("12ABC34501DE35").unwrap(),
            CompanyKind::Farm,
            f.ana.id(),
        )
        .unwrap();
        PgCompanyRepository::new(pool.clone())
            .register(&other, &action(other.id()))
            .await
            .unwrap();
        let foreign = partner(other.id(), "João", "52998224725");
        register_partners(&pool, &[&foreign]).await;

        let found = search_partner_ids(&pool, f.company.id(), "joao", 200)
            .await
            .unwrap();

        assert!(found.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn search_partner_ids_keeps_the_first_by_normalized_name_then_id_at_the_limit(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let cassio = partner(f.company.id(), "Silva Cassio", "52998224725");
        let first_ana = partner(f.company.id(), "Silva Ana", "11144477735");
        let second_ana = partner(f.company.id(), "SILVA ANA", "12345678909");
        register_partners(&pool, &[&cassio, &second_ana, &first_ana]).await;
        let (low, high) = if first_ana.id() < second_ana.id() {
            (first_ana.id(), second_ana.id())
        } else {
            (second_ana.id(), first_ana.id())
        };

        let found = search_partner_ids(&pool, f.company.id(), "silva", 2)
            .await
            .unwrap();

        assert_eq!(found, [low, high]);
    }

    async fn registered(pool: &PgPool, company_id: Uuid, name: &str, document: &str) -> Uuid {
        let stored = partner(company_id, name, document);
        PgPartnerRepository::new(pool.clone())
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        stored.id()
    }

    async fn fiscal_document(pool: &PgPool, company_id: Uuid, partner_id: Uuid, document: &str) {
        sqlx::query(
            "INSERT INTO party.partner_documents (id, company_id, partner_id, document, created_at)
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(partner_id)
        .bind(document)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_print_partners_include_removed_ones_and_never_another_company_s(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let live = registered(&pool, f.company.id(), "João", "52998224725").await;
        let removed = registered(&pool, f.company.id(), "Maria", "12345678909").await;
        sqlx::query("UPDATE party.partners SET deleted_at = now() WHERE id = $1")
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        let other = Company::new(
            "Fazenda Outra",
            Document::new("11444777000161").unwrap(),
            CompanyKind::Farm,
            f.owner.id(),
        )
        .unwrap();
        PgCompanyRepository::new(pool.clone())
            .register(&other, &action(other.id()))
            .await
            .unwrap();
        let stranger = registered(&pool, other.id(), "Outro", "52998224725").await;

        let found = find_partners_for_print(
            &pool,
            f.company.id(),
            &[live, removed, stranger, Uuid::now_v7()],
        )
        .await
        .unwrap();

        let by_id: Vec<(Uuid, bool)> = found.iter().map(|p| (p.id, p.removed)).collect();
        let mut expected = vec![(live, false), (removed, true)];
        expected.sort();
        assert_eq!(by_id, expected);
        assert!(
            find_partners_for_print(&pool, f.company.id(), &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_phoneless_partner_and_an_invalid_document_print_as_none(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let id = registered(&pool, f.company.id(), "João", "52998224725").await;
        let before = find_partners_for_print(&pool, f.company.id(), &[id])
            .await
            .unwrap();
        assert!(before[0].phone.is_some());
        assert!(before[0].document.is_some());
        sqlx::query("UPDATE party.partners SET phone = '', document = '123' WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();

        let found = find_partners_for_print(&pool, f.company.id(), &[id])
            .await
            .unwrap();

        assert_eq!(found[0].phone, None);
        assert_eq!(found[0].document, None);
        assert_eq!(found[0].name, "João");
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_with_several_active_fiscal_documents_prints_no_document_ie_or_address(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let single = registered(&pool, f.company.id(), "João", "52998224725").await;
        let several = registered(&pool, f.company.id(), "Maria", "12345678909").await;
        sqlx::query("UPDATE party.partners SET state_registration = '123456' WHERE id = ANY($1)")
            .bind(vec![single, several])
            .execute(&pool)
            .await
            .unwrap();
        let documents = |partner: Uuid| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, i64>(
                    "SELECT count(*) FROM party.partner_documents
                     WHERE partner_id = $1 AND removed_at IS NULL",
                )
                .bind(partner)
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        assert!(documents(single).await <= 1);
        fiscal_document(&pool, f.company.id(), several, "11444777000161").await;
        assert!(documents(several).await > 1);

        let found = find_partners_for_print(&pool, f.company.id(), &[single, several])
            .await
            .unwrap();

        let one = found.iter().find(|p| p.id == single).unwrap();
        assert!(one.document.is_some());
        assert_eq!(one.state_registration.as_deref(), Some("123456"));
        let many = found.iter().find(|p| p.id == several).unwrap();
        assert_eq!(many.document, None);
        assert_eq!(many.state_registration, None);
        assert_eq!(many.address, None);
        assert!(many.phone.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn a_corrupt_stored_address_prints_as_none(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let id = registered(&pool, f.company.id(), "João", "52998224725").await;
        sqlx::query(
            "INSERT INTO party.partner_addresses
               (partner_id, street, number, complement, district, city, city_code, state, zip)
             VALUES ($1, 'Rua A', '1', NULL, 'Centro', 'Curitiba', '4106902', 'PR', '123')",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

        let found = find_partners_for_print(&pool, f.company.id(), &[id])
            .await
            .unwrap();

        assert_eq!(found[0].address, None);
        assert_eq!(found[0].name, "João");
    }

    async fn address_row(pool: &PgPool, partner: Uuid, zip: &str, state: &str) {
        sqlx::query(
            "INSERT INTO party.partner_addresses
               (partner_id, street, number, complement, district, city, city_code, state, zip)
             VALUES ($1, 'Rua das Palmeiras', '100', 'Sala 2', 'Centro', 'Rio Verde', '5218805', $2, $3)",
        )
        .bind(partner)
        .bind(state)
        .bind(zip)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_stored_address_comes_back_whole_and_a_partner_without_one_has_none(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let with = registered(&pool, f.company.id(), "Com endereço", "52998224725").await;
        let without = registered(&pool, f.company.id(), "Sem endereço", "12345678909").await;
        address_row(&pool, with, "75901000", "GO").await;

        let found = find_partners_for_print(&pool, f.company.id(), &[with, without])
            .await
            .unwrap();

        let address = found
            .iter()
            .find(|partner| partner.id == with)
            .unwrap()
            .address
            .clone()
            .unwrap();
        assert_eq!(address.street(), "Rua das Palmeiras");
        assert_eq!(address.complement(), Some("Sala 2"));
        assert_eq!(address.zip(), "75901000");
        assert_eq!(
            found
                .iter()
                .find(|partner| partner.id == without)
                .unwrap()
                .address,
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_corrupt_stored_address_is_none_and_never_an_error(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let good = registered(&pool, f.company.id(), "Boa", "52998224725").await;
        let corrupt = registered(&pool, f.company.id(), "Corrompida", "12345678909").await;
        address_row(&pool, good, "75901000", "GO").await;
        address_row(&pool, corrupt, "ABC", "XX").await;

        let found = find_partners_for_print(&pool, f.company.id(), &[good, corrupt])
            .await
            .expect("one corrupt address must not fail the print query");

        assert!(
            found
                .iter()
                .find(|p| p.id == good)
                .unwrap()
                .address
                .is_some()
        );
        let bad = found.iter().find(|p| p.id == corrupt).unwrap();
        assert_eq!(bad.address, None);
        assert_eq!(bad.name, "Corrompida");
        assert!(bad.document.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn an_invalid_stored_phone_is_none_and_a_valid_one_is_the_stored_number(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let id = registered(&pool, f.company.id(), "João", "52998224725").await;
        let phone_of = |phone: &'static str| {
            let pool = pool.clone();
            let company = f.company.id();
            async move {
                sqlx::query("UPDATE party.partners SET phone = $2 WHERE id = $1")
                    .bind(id)
                    .bind(phone)
                    .execute(&pool)
                    .await
                    .unwrap();
                find_partners_for_print(&pool, company, &[id])
                    .await
                    .unwrap()
                    .remove(0)
                    .phone
            }
        };
        assert_eq!(phone_of("").await, None);
        assert_eq!(phone_of("abc").await, None);
        assert_eq!(
            phone_of("64999991234")
                .await
                .map(|phone| phone.as_str().to_string()),
            Some("+5564999991234".to_string()),
            "a national number is normalised, not dropped"
        );
        assert_eq!(phone_of("12").await, None);
        assert_eq!(
            phone_of("+5564999991234")
                .await
                .map(|phone| phone.as_str().to_string()),
            Some("+5564999991234".to_string())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_partner_keeps_every_field_and_a_removed_fiscal_document_does_not_count(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let id = registered(&pool, f.company.id(), "Maria", "12345678909").await;
        address_row(&pool, id, "75901000", "GO").await;
        fiscal_document(&pool, f.company.id(), id, "11444777000161").await;
        sqlx::query("UPDATE party.partner_documents SET removed_at = now() WHERE partner_id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE party.partners SET deleted_at = now() WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();

        let found = find_partners_for_print(&pool, f.company.id(), &[id])
            .await
            .unwrap();

        assert!(found[0].removed);
        assert_eq!(found[0].name, "Maria");
        assert!(
            found[0].document.is_some(),
            "a removed document row is not ambiguity"
        );
        assert!(found[0].address.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn duplicated_ids_and_a_foreign_company_answer_each_partner_once(pool: PgPool) {
        migrate(&pool).await;
        let f = fixture(&pool).await;
        let id = registered(&pool, f.company.id(), "João", "52998224725").await;
        let found = find_partners_for_print(&pool, f.company.id(), &[id, id, id])
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        let foreign = find_partners_for_print(&pool, Uuid::now_v7(), &[id])
            .await
            .unwrap();
        assert!(foreign.is_empty());
    }
}
