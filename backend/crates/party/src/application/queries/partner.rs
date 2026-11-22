use shared_kernel::RepositoryError;
use shared_kernel::value_objects::{Address, AddressFields, Document, PartnerType};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerSummary {
    pub id: Uuid,
    pub name: String,
    pub types: Vec<PartnerType>,
}

#[derive(FromRow)]
struct PartnerSummaryRow {
    id: Uuid,
    name: String,
    types: Vec<String>,
}

const FIND_PARTNERS: &str = "
SELECT id, name, types
FROM party.partners
WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL";

const FIND_PARTNER_IDS_INCLUDING_REMOVED: &str = "
SELECT id FROM party.partners WHERE company_id = $1 AND id = ANY($2)";

pub async fn find_partner_ids_including_removed(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_scalar(FIND_PARTNER_IDS_INCLUDING_REMOVED)
        .bind(company_id)
        .bind(ids)
        .fetch_all(pool)
        .await?)
}

pub(crate) fn parse_types(values: &[String]) -> Result<Vec<PartnerType>, RepositoryError> {
    values
        .iter()
        .map(|value| value.parse().map_err(corrupt))
        .collect()
}

pub async fn find_partners(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PartnerSummary>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, PartnerSummaryRow>(FIND_PARTNERS)
        .bind(company_id)
        .bind(ids)
        .fetch_all(pool)
        .await?;
    rows.into_iter()
        .map(|row| {
            Ok(PartnerSummary {
                id: row.id,
                name: row.name,
                types: parse_types(&row.types)?,
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerDetails {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
}

#[derive(FromRow)]
pub(crate) struct AddressRow {
    pub(crate) street: Option<String>,
    pub(crate) number: Option<String>,
    pub(crate) complement: Option<String>,
    pub(crate) district: Option<String>,
    pub(crate) city: Option<String>,
    pub(crate) city_code: Option<String>,
    pub(crate) state: Option<String>,
    pub(crate) zip: Option<String>,
}

impl AddressRow {
    pub(crate) fn into_address(self) -> Result<Option<Address>, RepositoryError> {
        let (
            Some(street),
            Some(number),
            Some(district),
            Some(city),
            Some(city_code),
            Some(state),
            Some(zip),
        ) = (
            self.street,
            self.number,
            self.district,
            self.city,
            self.city_code,
            self.state,
            self.zip,
        )
        else {
            return Ok(None);
        };
        Address::new(AddressFields {
            street,
            number,
            complement: self.complement,
            district,
            city,
            city_code,
            state,
            zip,
        })
        .map(Some)
        .map_err(corrupt)
    }
}

#[derive(FromRow)]
struct PartnerDetailsRow {
    id: Uuid,
    name: String,
    document: String,
    state_registration: Option<String>,
    #[sqlx(flatten)]
    address: AddressRow,
}

const FIND_PARTNER_DETAILS: &str = "
SELECT p.id, p.name, p.document, p.state_registration,
       a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
FROM party.partners p
LEFT JOIN party.partner_addresses a ON a.partner_id = p.id
WHERE p.company_id = $1 AND p.id = ANY($2) AND p.deleted_at IS NULL";

pub async fn find_partner_details(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PartnerDetails>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, PartnerDetailsRow>(FIND_PARTNER_DETAILS)
        .bind(company_id)
        .bind(ids)
        .fetch_all(pool)
        .await?;
    rows.into_iter()
        .map(|row| {
            Ok(PartnerDetails {
                id: row.id,
                name: row.name,
                document: Document::new(&row.document).map_err(corrupt)?,
                state_registration: row.state_registration,
                address: row.address.into_address()?,
            })
        })
        .collect()
}
