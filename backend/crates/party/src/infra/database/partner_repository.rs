use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::{Document, Phone};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::application::queries::{AddressRow, corrupt, parse_types};
use crate::application::repositories::{PartnerFilter, PartnerRepository};
use crate::enterprise::entities::{Partner, PartnerFields};

#[derive(FromRow)]
struct PartnerRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    phone: String,
    document: String,
    types: Vec<String>,
    state_registration: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    #[sqlx(flatten)]
    address: AddressRow,
}

impl PartnerRow {
    fn into_partner(self) -> Result<Partner, RepositoryError> {
        Partner::restore(
            self.id,
            self.company_id,
            PartnerFields {
                name: self.name,
                phone: Phone::new(&self.phone).map_err(corrupt)?,
                document: Document::new(&self.document).map_err(corrupt)?,
                types: parse_types(&self.types)?,
                state_registration: self.state_registration,
                address: self.address.into_address()?,
            },
            self.created_at,
            self.deleted_at,
        )
        .map_err(corrupt)
    }
}

const EXISTS_DOCUMENT: &str = "
SELECT EXISTS (
  SELECT 1 FROM party.partners
  WHERE company_id = $1 AND document = $2 AND deleted_at IS NULL AND ($3::UUID IS NULL OR id <> $3)
)";

const FIND_BY_ID: &str = "
SELECT p.id, p.company_id, p.name, p.phone, p.document, p.types, p.state_registration, p.created_at, p.deleted_at,
       a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
FROM party.partners p
LEFT JOIN party.partner_addresses a ON a.partner_id = p.id
WHERE p.company_id = $1 AND p.id = $2 AND ($3 OR p.deleted_at IS NULL)";

const LIST: &str = "
SELECT p.id, p.company_id, p.name, p.phone, p.document, p.types, p.state_registration, p.created_at, p.deleted_at,
       a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
FROM party.partners p
LEFT JOIN party.partner_addresses a ON a.partner_id = p.id
WHERE p.company_id = $1
  AND (CASE WHEN $7::UUID[] IS NULL THEN p.deleted_at IS NULL ELSE p.id = ANY($7) END)
  AND ($2::TEXT IS NULL OR $2 = ANY(p.types))
  AND (($3::TEXT IS NULL AND $4::TEXT IS NULL)
       OR strpos(p.normalized_name, $3) > 0
       OR left(p.document, length($4)) = $4)
ORDER BY p.created_at DESC, p.id DESC
LIMIT $5 OFFSET $6";

const COUNT: &str = "
SELECT count(*)
FROM party.partners p
WHERE p.company_id = $1
  AND (CASE WHEN $5::UUID[] IS NULL THEN p.deleted_at IS NULL ELSE p.id = ANY($5) END)
  AND ($2::TEXT IS NULL OR $2 = ANY(p.types))
  AND (($3::TEXT IS NULL AND $4::TEXT IS NULL)
       OR strpos(p.normalized_name, $3) > 0
       OR left(p.document, length($4)) = $4)";

const INSERT: &str = "
INSERT INTO party.partners (id, company_id, name, normalized_name, phone, document, types, state_registration, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)";

const UPDATE: &str = "
UPDATE party.partners SET name = $3, normalized_name = $4, phone = $5, document = $6, types = $7,
  state_registration = $8, deleted_at = $9
WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL";

const DELETE_ADDRESS: &str = "DELETE FROM party.partner_addresses WHERE partner_id = $1";

const INSERT_ADDRESS: &str = "
INSERT INTO party.partner_addresses (partner_id, street, number, complement, district, city, city_code, state, zip)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)";

const DELETE: &str = "DELETE FROM party.partners WHERE id = $1 AND company_id = $2";

pub(crate) struct PgPartnerRepository {
    pool: PgPool,
}

impl PgPartnerRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
        include_removed: bool,
    ) -> Result<Option<Partner>, RepositoryError> {
        sqlx::query_as::<_, PartnerRow>(FIND_BY_ID)
            .bind(company_id)
            .bind(id)
            .bind(include_removed)
            .fetch_optional(&self.pool)
            .await?
            .map(PartnerRow::into_partner)
            .transpose()
    }
}

fn types(partner: &Partner) -> Vec<&'static str> {
    partner.types().iter().map(|t| t.as_str()).collect()
}

async fn save_address(conn: &mut PgConnection, partner: &Partner) -> Result<(), RepositoryError> {
    sqlx::query(DELETE_ADDRESS)
        .bind(partner.id())
        .execute(&mut *conn)
        .await?;
    if let Some(address) = partner.address() {
        sqlx::query(INSERT_ADDRESS)
            .bind(partner.id())
            .bind(address.street())
            .bind(address.number())
            .bind(address.complement())
            .bind(address.district())
            .bind(address.city())
            .bind(address.city_code())
            .bind(address.state())
            .bind(address.zip())
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[async_trait]
impl PartnerRepository for PgPartnerRepository {
    async fn exists_document(
        &self,
        company_id: Uuid,
        document: &Document,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        sqlx::query_scalar(EXISTS_DOCUMENT)
            .bind(company_id)
            .bind(document.as_str())
            .bind(except)
            .fetch_one(&self.pool)
            .await
            .map_err(RepositoryError::from)
    }

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        self.find(company_id, id, false).await
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        self.find(company_id, id, true).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PartnerFilter,
        page: &PageRequest,
    ) -> Result<Page<Partner>, RepositoryError> {
        let partner_type = filter.partner_type.map(|t| t.as_str());
        let rows = sqlx::query_as::<_, PartnerRow>(LIST)
            .bind(company_id)
            .bind(partner_type)
            .bind(filter.name.as_deref())
            .bind(filter.document_prefix.as_deref())
            .bind(page.limit())
            .bind(page.offset())
            .bind(filter.ids.as_deref())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .bind(partner_type)
            .bind(filter.name.as_deref())
            .bind(filter.document_prefix.as_deref())
            .bind(filter.ids.as_deref())
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(PartnerRow::into_partner)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn register(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(INSERT)
            .bind(partner.id())
            .bind(partner.company_id())
            .bind(partner.name())
            .bind(partner.normalized_name())
            .bind(partner.phone().as_str())
            .bind(partner.document().as_str())
            .bind(types(partner))
            .bind(partner.state_registration())
            .bind(partner.created_at())
            .bind(partner.deleted_at())
            .execute(&mut *tx)
            .await?;
        save_address(&mut tx, partner).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        Ok(tx.commit().await?)
    }

    async fn update(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(UPDATE)
            .bind(partner.id())
            .bind(partner.company_id())
            .bind(partner.name())
            .bind(partner.normalized_name())
            .bind(partner.phone().as_str())
            .bind(partner.document().as_str())
            .bind(types(partner))
            .bind(partner.state_registration())
            .bind(partner.deleted_at())
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if updated == 0 {
            return Err(RepositoryError::Conflict("partners_deleted_at".into()));
        }
        save_address(&mut tx, partner).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        Ok(tx.commit().await?)
    }

    async fn purge(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query(DELETE)
            .bind(partner.id())
            .bind(partner.company_id())
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if deleted == 0 {
            return Ok(());
        }
        outbox::enqueue(&mut tx, action, events).await?;
        Ok(tx.commit().await?)
    }
}
