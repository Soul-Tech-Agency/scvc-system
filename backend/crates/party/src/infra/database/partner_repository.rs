use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::value_objects::{
    Address, AddressFields, Document, DocumentKind, PartnerType, Phone,
};
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::partner_document_repository::sync_documents;
use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use crate::application::ports::partner_purge_guard::PartnerPurgeGuard;
use crate::application::repositories::traits::partner_repository::{
    PartnerFilter, PartnerName, PartnerRepository,
};
use crate::application::usecases::partner_document::SEVERAL_DOCUMENTS_OPEN;
use crate::enterprise::entities::partner::{Partner, PartnerRecord};
use crate::enterprise::value_objects::partner::person_kind::PersonKind;
use crate::enterprise::value_objects::partner::phones::{PartnerPhone, PartnerPhones, PhoneLabel};
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

macro_rules! select_partners {
    () => {
        "SELECT p.id, p.company_id, p.name, p.phone, p.document,
                p.document IS NULL AND p.document_root IS NOT NULL AS several_cnpjs,
                p.person_kind, p.types, p.state_registration, p.created_at, p.deleted_at,
                a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
         FROM party.partners p
         LEFT JOIN party.partner_addresses a ON a.partner_id = p.id"
    };
}

macro_rules! document_taken_sql {
    ($length:literal) => {
        concat!(
            "SELECT EXISTS (
               SELECT 1 FROM party.partners
               WHERE company_id = $1 AND document = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))
             OR EXISTS (
               SELECT 1 FROM party.partner_documents
               WHERE company_id = $1 AND document = $2 AND removed_at IS NULL
                 AND length(document) = ",
            $length,
            "
                 AND ($3::uuid IS NULL OR partner_id <> $3))"
        )
    };
}

macro_rules! filter_partners {
    () => {
        " WHERE p.company_id = $1 AND p.deleted_at IS NULL
            AND ($2::text IS NULL OR $2 = ANY(p.types))
            AND ($3::text IS NULL
                 OR p.normalized_name LIKE '%' || $3 || '%'
                 OR p.document LIKE $4 || '%'
                 OR ($4::text IS NOT NULL AND EXISTS (
                   SELECT 1 FROM party.partner_documents pd
                   WHERE pd.company_id = p.company_id AND pd.partner_id = p.id
                     AND pd.removed_at IS NULL AND pd.document LIKE $4 || '%'))
                 OR ($5::text IS NOT NULL
                     AND (p.phone LIKE '+' || $5 || '%' OR p.phone LIKE '+55' || $5 || '%'
                          OR EXISTS (
                            SELECT 1 FROM party.partner_phones ph
                            WHERE ph.company_id = p.company_id AND ph.partner_id = p.id
                              AND (ph.phone LIKE '+' || $5 || '%'
                                   OR ph.phone LIKE '+55' || $5 || '%')))))
            AND ($6::bool IS NULL
                 OR (((p.document IS NULL AND p.document_root IS NULL) OR p.phone = '') = $6))
            AND ($7::uuid[] IS NULL
                 OR (NOT 'employee' = ANY(p.types) AND p.id <> ALL($7)))"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct PartnerRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub phone: String,
    pub document: Option<String>,
    pub several_cnpjs: bool,
    pub person_kind: Option<String>,
    pub types: Vec<String>,
    pub state_registration: Option<String>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    #[sqlx(flatten)]
    pub address: AddressRow,
}

#[derive(sqlx::FromRow)]
pub(super) struct AddressRow {
    pub street: Option<String>,
    pub number: Option<String>,
    pub complement: Option<String>,
    pub district: Option<String>,
    pub city: Option<String>,
    pub city_code: Option<String>,
    pub state: Option<String>,
    pub zip: Option<String>,
}

impl AddressRow {
    pub(super) fn into_address(self) -> Result<Option<Address>, RepositoryError> {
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

pub(super) fn partner_types(values: &[String]) -> Result<Vec<PartnerType>, RepositoryError> {
    values
        .iter()
        .map(|value| value.parse::<PartnerType>().map_err(corrupt))
        .collect()
}

#[derive(sqlx::FromRow)]
struct PhoneRow {
    partner_id: Uuid,
    phone: String,
    label: Option<String>,
    is_main: bool,
}

fn partner_phones(
    partner: (Uuid, Uuid),
    legacy: &str,
    rows: Vec<PhoneRow>,
) -> Result<PartnerPhones, RepositoryError> {
    if legacy.is_empty() {
        if !rows.is_empty() {
            let (company_id, partner_id) = partner;
            tracing::warn!(
                %company_id,
                %partner_id,
                "partner has phone rows but an empty party.partners.phone, reading it as no phone"
            );
        }
        return Ok(PartnerPhones::empty());
    }
    let legacy = Phone::new(legacy).map_err(corrupt)?;
    let mut phones = rows
        .into_iter()
        .map(|row| {
            let label = row
                .label
                .as_deref()
                .map(PhoneLabel::new)
                .transpose()
                .map_err(corrupt)?
                .flatten();
            Ok(PartnerPhone::new(
                Phone::new(&row.phone).map_err(corrupt)?,
                label,
                row.is_main,
            ))
        })
        .collect::<Result<Vec<_>, RepositoryError>>()?;
    if !phones
        .iter()
        .any(|phone| phone.is_main() && phone.phone() == &legacy)
    {
        let (company_id, partner_id) = partner;
        tracing::warn!(
            %company_id,
            %partner_id,
            "partner phones out of step with party.partners.phone, reading the legacy phone as main"
        );
        phones.retain(|phone| !phone.is_main() && phone.phone() != &legacy);
        phones.insert(0, PartnerPhone::new(legacy, None, true));
    }
    PartnerPhones::new(phones).map_err(corrupt)
}

async fn load_phones<'c>(
    conn: impl sqlx::PgExecutor<'c>,
    company_id: Uuid,
    partner_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<PhoneRow>>, RepositoryError> {
    let rows: Vec<PhoneRow> = sqlx::query_as(
        "SELECT partner_id, phone, label, is_main FROM party.partner_phones
         WHERE company_id = $1 AND partner_id = ANY($2)
         ORDER BY partner_id, is_main DESC, position",
    )
    .bind(company_id)
    .bind(partner_ids)
    .fetch_all(conn)
    .await?;
    let mut grouped: HashMap<Uuid, Vec<PhoneRow>> = HashMap::new();
    for row in rows {
        grouped.entry(row.partner_id).or_default().push(row);
    }
    Ok(grouped)
}

impl PgPartnerRepository {
    async fn with_phones(
        &self,
        company_id: Uuid,
        rows: Vec<PartnerRow>,
    ) -> Result<Vec<Partner>, RepositoryError> {
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut phones = load_phones(&self.pool, company_id, &ids).await?;
        rows.into_iter()
            .map(|row| {
                let listed = phones.remove(&row.id).unwrap_or_default();
                row.into_partner(listed)
            })
            .collect()
    }

    async fn one(
        &self,
        company_id: Uuid,
        row: Option<PartnerRow>,
    ) -> Result<Option<Partner>, RepositoryError> {
        Ok(self
            .with_phones(company_id, row.into_iter().collect())
            .await?
            .pop())
    }
}

impl PartnerRow {
    fn into_partner(self, phones: Vec<PhoneRow>) -> Result<Partner, RepositoryError> {
        Partner::restore(PartnerRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            phones: partner_phones((self.company_id, self.id), &self.phone, phones)?,
            document: self
                .document
                .as_deref()
                .map(Document::new)
                .transpose()
                .map_err(corrupt)?,
            several_cnpjs: self.several_cnpjs,
            person_kind: self
                .person_kind
                .as_deref()
                .map(str::parse::<PersonKind>)
                .transpose()
                .map_err(corrupt)?,
            types: partner_types(&self.types)?,
            state_registration: self
                .state_registration
                .as_deref()
                .map(StateRegistration::new)
                .transpose()
                .map_err(corrupt)?,
            address: self.address.into_address()?,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgPartnerRepository {
    pool: PgPool,
}

impl PgPartnerRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub(super) fn types_of(partner: &Partner) -> Vec<&'static str> {
    partner.types().iter().map(PartnerType::as_str).collect()
}

async fn write_phones(conn: &mut PgConnection, partner: &Partner) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM party.partner_phones WHERE company_id = $1 AND partner_id = $2")
        .bind(partner.company_id())
        .bind(partner.id())
        .execute(&mut *conn)
        .await?;
    let created_at = Utc::now();
    for (position, phone) in (1_i16..).zip(partner.phones().as_slice()) {
        sqlx::query(
            "INSERT INTO party.partner_phones
               (id, company_id, partner_id, position, phone, label, is_main, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::now_v7())
        .bind(partner.company_id())
        .bind(partner.id())
        .bind(position)
        .bind(phone.phone().as_str())
        .bind(phone.label().map(PhoneLabel::as_str))
        .bind(phone.is_main())
        .bind(created_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Tells whether the address changed.
pub(super) async fn write_address(
    conn: &mut PgConnection,
    partner: &Partner,
) -> Result<bool, RepositoryError> {
    let Some(address) = partner.address() else {
        let cleared = sqlx::query("DELETE FROM party.partner_addresses WHERE partner_id = $1")
            .bind(partner.id())
            .execute(&mut *conn)
            .await?;
        return Ok(cleared.rows_affected() > 0);
    };

    let written = sqlx::query(
        "INSERT INTO party.partner_addresses AS stored
           (partner_id, street, number, complement, district, city, city_code, state, zip)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (partner_id) DO UPDATE SET
           street = EXCLUDED.street, number = EXCLUDED.number, complement = EXCLUDED.complement,
           district = EXCLUDED.district, city = EXCLUDED.city, city_code = EXCLUDED.city_code,
           state = EXCLUDED.state, zip = EXCLUDED.zip
         WHERE (stored.street, stored.number, stored.complement, stored.district, stored.city,
                stored.city_code, stored.state, stored.zip)
           IS DISTINCT FROM
               (EXCLUDED.street, EXCLUDED.number, EXCLUDED.complement, EXCLUDED.district,
                EXCLUDED.city, EXCLUDED.city_code, EXCLUDED.state, EXCLUDED.zip)",
    )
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
    Ok(written.rows_affected() > 0)
}

impl PgPartnerRepository {
    async fn insert(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(attempt) = attempt {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, partner.id()).await?;
        }
        sqlx::query(
            "INSERT INTO party.partners
               (id, company_id, name, normalized_name, phone, document, person_kind, types,
                state_registration, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(partner.id())
        .bind(partner.company_id())
        .bind(partner.name())
        .bind(partner.normalized_name().as_str())
        .bind(partner.phone().map_or("", Phone::as_str))
        .bind(partner.document().map(Document::as_str))
        .bind(partner.person_kind().as_str())
        .bind(types_of(partner))
        .bind(partner.state_registration().map(StateRegistration::as_str))
        .bind(partner.created_at())
        .bind(partner.deleted_at())
        .execute(&mut *tx)
        .await?;
        let new_address = write_address(&mut tx, partner).await?;
        write_phones(&mut tx, partner).await?;
        sync_documents(&mut tx, partner, new_address, SEVERAL_DOCUMENTS_OPEN).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[async_trait]
impl PartnerRepository for PgPartnerRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        let row = sqlx::query_as::<_, PartnerRow>(concat!(
            select_partners!(),
            " WHERE p.company_id = $1 AND p.id = $2 AND p.deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        self.one(company_id, row).await
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        let row = sqlx::query_as::<_, PartnerRow>(concat!(
            select_partners!(),
            " WHERE p.company_id = $1 AND p.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        self.one(company_id, row).await
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PartnerName>, RepositoryError> {
        let rows: Vec<(Uuid, String, bool)> = sqlx::query_as(
            "SELECT id, name, deleted_at IS NOT NULL FROM party.partners
             WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, name, removed)| PartnerName { id, name, removed })
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PartnerFilter,
        page: &PageRequest,
    ) -> Result<Page<Partner>, RepositoryError> {
        let partner_type = filter
            .partner_type
            .map(|partner_type| partner_type.as_str());
        let name = filter.search.as_ref().map(|search| search.name.as_str());
        let document = filter
            .search
            .as_ref()
            .and_then(|search| search.document.as_deref());
        let phone = filter
            .search
            .as_ref()
            .and_then(|search| search.phone.as_deref());

        let rows = sqlx::query_as::<_, PartnerRow>(concat!(
            select_partners!(),
            filter_partners!(),
            " ORDER BY p.created_at DESC, p.id DESC LIMIT $8 OFFSET $9"
        ))
        .bind(company_id)
        .bind(partner_type)
        .bind(name)
        .bind(document)
        .bind(phone)
        .bind(filter.incomplete)
        .bind(filter.without_employees.as_deref())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let items = self.with_phones(company_id, rows).await?;

        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM party.partners p",
            filter_partners!()
        ))
        .bind(company_id)
        .bind(partner_type)
        .bind(name)
        .bind(document)
        .bind(phone)
        .bind(filter.incomplete)
        .bind(filter.without_employees.as_deref())
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn document_taken(
        &self,
        company_id: Uuid,
        document: &Document,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        let sql = match document.kind() {
            DocumentKind::Cnpj => document_taken_sql!(14),
            DocumentKind::Cpf => document_taken_sql!(11),
        };
        Ok(sqlx::query_scalar(sql)
            .bind(company_id)
            .bind(document.as_str())
            .bind(except)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn register(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.insert(partner, action, None).await
    }

    async fn register_attempt(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        attempt: &Attempt,
    ) -> Result<(), RepositoryError> {
        self.insert(partner, action, Some(attempt)).await
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn save(
        &self,
        partner: &Partner,
        read_document: Option<&Document>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        write_partner(&mut tx, partner, read_document).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        previous: &Partner,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM party.partners WHERE company_id = $1 AND id = $2 FOR UPDATE")
            .bind(partner.company_id())
            .bind(partner.id())
            .execute(&mut *tx)
            .await?;
        let row = sqlx::query_as::<_, PartnerRow>(concat!(
            select_partners!(),
            " WHERE p.company_id = $1 AND p.id = $2"
        ))
        .bind(partner.company_id())
        .bind(partner.id())
        .fetch_optional(&mut *tx)
        .await?;
        let mut phones = load_phones(&mut *tx, partner.company_id(), &[partner.id()]).await?;
        let stored = row
            .map(|row| row.into_partner(phones.remove(&partner.id()).unwrap_or_default()))
            .transpose()?;
        if stored.as_ref() != Some(previous) {
            return Err(RepositoryError::Conflict("party.partners".to_string()));
        }
        write_partner(&mut tx, partner, previous.document()).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        guard: &PartnerPurgeGuard,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        sqlx::query("SELECT 1 FROM party.partners WHERE company_id = $1 AND id = $2 FOR UPDATE")
            .bind(partner.company_id())
            .bind(partner.id())
            .execute(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
        guard.check(partner.company_id(), partner.id()).await?;
        delete_partner(&mut tx, partner).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(())
    }
}

async fn write_partner(
    conn: &mut PgConnection,
    partner: &Partner,
    read_document: Option<&Document>,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE party.partners SET
           name = $3, normalized_name = $4, phone = $5, document = $6, person_kind = $7,
           types = $8, state_registration = $9, deleted_at = $10
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
           AND document IS NOT DISTINCT FROM $11",
    )
    .bind(partner.id())
    .bind(partner.company_id())
    .bind(partner.name())
    .bind(partner.normalized_name().as_str())
    .bind(partner.phone().map_or("", Phone::as_str))
    .bind(partner.document().map(Document::as_str))
    .bind(partner.person_kind().as_str())
    .bind(types_of(partner))
    .bind(partner.state_registration().map(StateRegistration::as_str))
    .bind(partner.deleted_at())
    .bind(read_document.map(Document::as_str))
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(RepositoryError::Conflict("party.partners".to_string()));
    }
    let new_address = write_address(conn, partner).await?;
    write_phones(conn, partner).await?;
    sync_documents(conn, partner, new_address, SEVERAL_DOCUMENTS_OPEN).await
}

async fn delete_partner(conn: &mut PgConnection, partner: &Partner) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM party.company_links WHERE partner_id = $1")
        .bind(partner.id())
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM party.partner_phones WHERE company_id = $1 AND partner_id = $2")
        .bind(partner.company_id())
        .bind(partner.id())
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM party.partner_documents WHERE company_id = $1 AND partner_id = $2")
        .bind(partner.company_id())
        .bind(partner.id())
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE party.write_idempotency SET request_hash = repeat('0', 64)
         WHERE company_id = $1 AND record_id = $2",
    )
    .bind(partner.company_id())
    .bind(partner.id())
    .execute(&mut *conn)
    .await?;
    let deleted = sqlx::query("DELETE FROM party.partners WHERE id = $1 AND company_id = $2")
        .bind(partner.id())
        .bind(partner.company_id())
        .execute(&mut *conn)
        .await?;
    if deleted.rows_affected() != 1 {
        return Err(RepositoryError::Conflict("party.partners".to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::PartnerPurged;

    use super::*;
    use crate::application::ports::fakes::open_items::FakeOpenItems;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::partner_repository::PartnerSearch;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{
        anonymous, bruno, company_owned_by, nothing_open, partner,
    };
    use crate::enterprise::entities::company::Company;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::testing::{migrate, outbox_types, wait_for_a_row_lock_wait};
    use crate::infra::database::user_repository::PgUserRepository;

    struct WarnSeen(std::sync::Arc<std::sync::atomic::AtomicBool>);

    impl tracing::Subscriber for WarnSeen {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            if *event.metadata().level() == tracing::Level::WARN {
                self.0.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }

    #[test]
    fn an_empty_legacy_phone_with_phone_rows_reads_as_no_phone_and_warns() {
        let row = PhoneRow {
            partner_id: Uuid::now_v7(),
            phone: "+5514988887777".to_string(),
            label: None,
            is_main: true,
        };
        let seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let phones = tracing::subscriber::with_default(WarnSeen(seen.clone()), || {
            partner_phones((Uuid::now_v7(), Uuid::now_v7()), "", vec![row]).unwrap()
        });
        assert!(phones.is_empty());
        assert!(seen.load(std::sync::atomic::Ordering::SeqCst));

        let quiet = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        tracing::subscriber::with_default(WarnSeen(quiet.clone()), || {
            partner_phones((Uuid::now_v7(), Uuid::now_v7()), "", vec![]).unwrap()
        });
        assert!(!quiet.load(std::sync::atomic::Ordering::SeqCst));
    }

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.partner.test", "partner", id)
    }

    async fn company(pool: &PgPool) -> Company {
        let owner = bruno();
        PgUserRepository::new(pool.clone())
            .register(&owner, &action(owner.id()), &[])
            .await
            .unwrap();
        let company = company_owned_by(owner.id());
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        company
    }

    fn address() -> Address {
        Address::new(AddressFields {
            street: "Rua das Flores".to_string(),
            number: "100".to_string(),
            complement: Some("Sala 2".to_string()),
            district: "Centro".to_string(),
            city: "Bauru".to_string(),
            city_code: "3506003".to_string(),
            state: "SP".to_string(),
            zip: "17010000".to_string(),
        })
        .unwrap()
    }

    fn page() -> PageRequest {
        PageRequest::new(None, None).unwrap()
    }

    async fn names(
        repository: &PgPartnerRepository,
        company_id: Uuid,
        filter: PartnerFilter,
    ) -> Vec<String> {
        repository
            .list(company_id, &filter, &page())
            .await
            .unwrap()
            .items
            .iter()
            .map(|partner| partner.name().to_string())
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn names_tell_the_removed_partners_too_and_stay_inside_the_company(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let joao = partner(company.id(), "João", "52998224725");
        let mut maria = partner(company.id(), "Maria", "11144477735");
        for partner in [&joao, &maria] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }
        maria.remove();
        repository
            .save(&maria, maria.document(), &action(maria.id()))
            .await
            .unwrap();
        let ids = [joao.id(), maria.id(), Uuid::now_v7()];

        let mut found = repository.names(company.id(), &ids).await.unwrap();
        found.sort_by(|a, b| a.name.cmp(&b.name));

        let rows: Vec<_> = found
            .iter()
            .map(|partner| (partner.id, partner.name.as_str(), partner.removed))
            .collect();
        assert_eq!(
            rows,
            [(joao.id(), "João", false), (maria.id(), "Maria", true)]
        );
        assert!(
            repository
                .names(Uuid::now_v7(), &ids)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_loads_a_partner_with_its_address(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let mut expected = partner(company.id(), "João", "52998224725");
        expected
            .change_types(vec![PartnerType::Producer, PartnerType::Driver])
            .unwrap();
        expected.change_address(Some(address()));
        expected.change_state_registration(Some(StateRegistration::new("ISENTO").unwrap()));

        repository
            .register(&expected, &action(expected.id()))
            .await
            .unwrap();

        let loaded = repository
            .find_by_id(company.id(), expected.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loaded.name(), expected.name());
        assert_eq!(loaded.types(), expected.types());
        assert_eq!(loaded.address(), Some(&address()));
        assert_eq!(loaded.state_registration(), expected.state_registration());
        assert_eq!(loaded.document(), expected.document());
        assert!(
            repository
                .find_by_id(Uuid::now_v7(), expected.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_removed_since_it_was_read_is_neither_edited_nor_removed_again(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let read = partner(company.id(), "João", "52998224725");
        repository
            .register(&read, &action(read.id()))
            .await
            .unwrap();
        let (mut edited, mut removed) = (read.clone(), read.clone());
        edited.rename("João da Silva").unwrap();
        removed.remove();
        repository
            .save(&removed, read.document(), &action(read.id()))
            .await
            .unwrap();
        let stored = repository.find_any(company.id(), read.id()).await.unwrap();

        for late in [&edited, &removed] {
            assert!(matches!(
                repository
                    .save(late, read.document(), &action(read.id()))
                    .await,
                Err(RepositoryError::Conflict(_))
            ));
        }

        assert!(stored.as_ref().unwrap().deleted_at().is_some());
        assert_eq!(
            repository.find_any(company.id(), read.id()).await.unwrap(),
            stored
        );
        let active_documents: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.partner_documents
             WHERE partner_id = $1 AND removed_at IS NULL",
        )
        .bind(read.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(active_documents, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn save_clears_the_address_and_remove_hides_the_partner(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_address(Some(address()));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();

        stored.change_address(None);
        repository
            .save(&stored, stored.document(), &action(stored.id()))
            .await
            .unwrap();
        let reloaded = repository
            .find_by_id(company.id(), stored.id())
            .await
            .unwrap()
            .unwrap();
        stored.remove();
        repository
            .save(&stored, stored.document(), &action(stored.id()))
            .await
            .unwrap();

        assert_eq!(reloaded.address(), None);
        let addresses: i64 = sqlx::query_scalar("SELECT count(*) FROM party.partner_addresses")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(addresses, 0);
        assert!(
            repository
                .find_by_id(company.id(), stored.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .find_any(company.id(), stored.id())
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn leaves_out_and_does_not_count_the_employees(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let joao = partner(company.id(), "JOÃO da Silva", "52998224725");
        let mut maria = partner(company.id(), "Maria Transportes", "11444777000161");
        maria.change_types(vec![PartnerType::Carrier]).unwrap();
        for partner in [&joao, &maria] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }

        let mut ana = partner(company.id(), "Ana Lima", "39053344705");
        ana.change_types(vec![PartnerType::Employee, PartnerType::Carrier])
            .unwrap();
        repository.register(&ana, &action(ana.id())).await.unwrap();
        for (former, left) in [
            (vec![], vec!["Maria Transportes", "JOÃO da Silva"]),
            (vec![joao.id()], vec!["Maria Transportes"]),
        ] {
            let filter = PartnerFilter {
                without_employees: Some(former),
                ..PartnerFilter::default()
            };
            let found = repository
                .list(company.id(), &filter, &page())
                .await
                .unwrap();
            assert_eq!(found.total, left.len() as i64);
            assert_eq!(names(&repository, company.id(), filter).await, left);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn lists_filtered_by_type_and_search(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let joao = partner(company.id(), "JOÃO da Silva", "52998224725");
        let mut maria = partner(company.id(), "Maria Transportes", "11444777000161");
        maria.change_types(vec![PartnerType::Carrier]).unwrap();
        for partner in [&joao, &maria] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }

        assert_eq!(
            names(&repository, company.id(), PartnerFilter::default()).await,
            ["Maria Transportes", "JOÃO da Silva"]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                PartnerFilter {
                    partner_type: Some(PartnerType::Carrier),
                    search: None,
                    incomplete: None,
                    without_employees: None,
                }
            )
            .await,
            ["Maria Transportes"]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                PartnerFilter {
                    partner_type: None,
                    search: PartnerSearch::new("joao"),
                    incomplete: None,
                    without_employees: None,
                }
            )
            .await,
            ["JOÃO da Silva"]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                PartnerFilter {
                    partner_type: None,
                    search: PartnerSearch::new("11.444.777"),
                    incomplete: None,
                    without_employees: None,
                }
            )
            .await,
            ["Maria Transportes"]
        );
        let page = repository
            .list(
                company.id(),
                &PartnerFilter {
                    partner_type: Some(PartnerType::Driver),
                    search: None,
                    incomplete: None,
                    without_employees: None,
                },
                &page(),
            )
            .await
            .unwrap();
        assert_eq!(page.total, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn stores_a_broker_alone_or_with_another_type_and_lists_it_by_type(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let mut alone = partner(company.id(), "Corretor Silva", "52998224725");
        alone.change_types(vec![PartnerType::Broker]).unwrap();
        let mut both = partner(company.id(), "Produtor e Corretor", "11144477735");
        both.change_types(vec![PartnerType::Producer, PartnerType::Broker])
            .unwrap();
        let other = partner(company.id(), "Só Produtor", "12345678909");
        for partner in [&alone, &both, &other] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }

        let loaded = repository
            .find_by_id(company.id(), both.id())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(
            loaded.types(),
            &[PartnerType::Producer, PartnerType::Broker]
        );
        assert_eq!(
            repository
                .find_by_id(company.id(), alone.id())
                .await
                .unwrap()
                .unwrap()
                .types(),
            &[PartnerType::Broker]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                PartnerFilter {
                    partner_type: Some(PartnerType::Broker),
                    search: None,
                    incomplete: None,
                    without_employees: None,
                }
            )
            .await,
            ["Produtor e Corretor", "Corretor Silva"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn stores_an_employee_and_a_supplier_alone_or_with_another_type_and_lists_them_by_type(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let mut employee = partner(company.id(), "Funcionário José", "52998224725");
        employee.change_types(vec![PartnerType::Employee]).unwrap();
        let mut supplier = partner(company.id(), "Loja B", "11144477735");
        supplier.change_types(vec![PartnerType::Supplier]).unwrap();
        let mut both = partner(company.id(), "Produtor e Fornecedor", "12345678909");
        both.change_types(vec![
            PartnerType::Producer,
            PartnerType::Employee,
            PartnerType::Supplier,
        ])
        .unwrap();
        for partner in [&employee, &supplier, &both] {
            repository
                .register(partner, &action(partner.id()))
                .await
                .unwrap();
        }

        for (stored, types) in [
            (&employee, vec![PartnerType::Employee]),
            (&supplier, vec![PartnerType::Supplier]),
            (
                &both,
                vec![
                    PartnerType::Producer,
                    PartnerType::Employee,
                    PartnerType::Supplier,
                ],
            ),
        ] {
            assert_eq!(
                repository
                    .find_by_id(company.id(), stored.id())
                    .await
                    .unwrap()
                    .unwrap()
                    .types(),
                types.as_slice()
            );
        }
        for (partner_type, expected) in [
            (
                PartnerType::Employee,
                ["Produtor e Fornecedor", "Funcionário José"],
            ),
            (PartnerType::Supplier, ["Produtor e Fornecedor", "Loja B"]),
        ] {
            assert_eq!(
                names(
                    &repository,
                    company.id(),
                    PartnerFilter {
                        partner_type: Some(partner_type),
                        search: None,
                        incomplete: None,
                        without_employees: None,
                    }
                )
                .await,
                expected
            );
        }
    }

    const WIDEN: &str = include_str!(
        "../../../migrations/20261017201232_add_employee_and_supplier_partner_types.up.sql"
    );
    const NARROW: &str = include_str!(
        "../../../migrations/20261017201232_add_employee_and_supplier_partner_types.down.sql"
    );

    async fn run_sql(pool: &PgPool, sql: &'static str) -> Result<(), sqlx::Error> {
        sqlx::raw_sql(sql).execute(pool).await.map(|_| ())
    }

    async fn check_allows_supplier(pool: &PgPool) -> bool {
        let definition: String = sqlx::query_scalar(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conname = 'partners_types_check'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        definition.contains("supplier") && definition.contains("employee")
    }

    #[sqlx::test(migrations = false)]
    async fn the_down_file_refuses_to_narrow_the_check_while_an_employee_or_a_supplier_is_stored(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());

        for (types, document) in [
            (vec![PartnerType::Employee], "52998224725"),
            (vec![PartnerType::Supplier], "11144477735"),
            (
                vec![PartnerType::Producer, PartnerType::Supplier],
                "12345678909",
            ),
        ] {
            let mut stored = partner(company.id(), "Parceiro", document);
            stored.change_types(types.clone()).unwrap();
            repository
                .register(&stored, &action(stored.id()))
                .await
                .unwrap();

            let refused = run_sql(&pool, NARROW).await.unwrap_err().to_string();

            assert!(
                refused.contains("party.partners has partners of type employee or supplier"),
                "{types:?}: {refused}"
            );
            assert!(check_allows_supplier(&pool).await, "{types:?}");
            assert_eq!(
                repository
                    .find_by_id(company.id(), stored.id())
                    .await
                    .unwrap()
                    .unwrap()
                    .types(),
                types.as_slice()
            );
            sqlx::query("DELETE FROM party.partner_documents WHERE partner_id = $1")
                .bind(stored.id())
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query("DELETE FROM party.partners WHERE id = $1")
                .bind(stored.id())
                .execute(&pool)
                .await
                .unwrap();
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_up_file_widens_the_check_over_existing_partners_and_the_down_file_reverts_it(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        run_sql(&pool, NARROW).await.unwrap();
        assert!(!check_allows_supplier(&pool).await);
        let mut customer = partner(company.id(), "Cliente", "52998224725");
        customer.change_types(vec![PartnerType::Customer]).unwrap();
        let mut broker = partner(company.id(), "Corretor e Produtor", "11144477735");
        broker
            .change_types(vec![PartnerType::Producer, PartnerType::Broker])
            .unwrap();
        for stored in [&customer, &broker] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }
        let mut employee = partner(company.id(), "Funcionário", "12345678909");
        employee.change_types(vec![PartnerType::Employee]).unwrap();
        assert!(
            repository
                .register(&employee, &action(employee.id()))
                .await
                .is_err()
        );

        run_sql(&pool, WIDEN).await.unwrap();

        assert!(check_allows_supplier(&pool).await);
        for stored in [&customer, &broker] {
            let loaded = repository
                .find_by_id(company.id(), stored.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(loaded.name(), stored.name());
            assert_eq!(loaded.types(), stored.types());
        }
        repository
            .register(&employee, &action(employee.id()))
            .await
            .unwrap();
        run_sql(&pool, NARROW).await.unwrap_err();
        assert!(check_allows_supplier(&pool).await);
    }

    #[sqlx::test(migrations = false)]
    async fn the_check_still_refuses_an_unknown_type_and_an_empty_list(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;

        for types in ["{foreman}", "{}", "{employee,foreman}", "{Employee}"] {
            let result = sqlx::query(
                "INSERT INTO party.partners (id, company_id, name, normalized_name, phone, document, types, created_at)
                 VALUES ($1, $2, 'X', 'x', '+5514999999999', '52998224725', $3::text[], now())",
            )
            .bind(Uuid::now_v7())
            .bind(company.id())
            .bind(types)
            .execute(&pool)
            .await;

            assert!(result.is_err(), "{types}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_document_is_unique_among_the_companys_active_partners(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool);
        let first = partner(company.id(), "João", "52998224725");
        repository
            .register(&first, &action(first.id()))
            .await
            .unwrap();
        let twin = partner(company.id(), "Outro", "52998224725");

        assert!(
            repository
                .document_taken(company.id(), first.document().unwrap(), None)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .document_taken(company.id(), first.document().unwrap(), Some(first.id()))
                .await
                .unwrap()
        );
        assert!(matches!(
            repository.register(&twin, &action(twin.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_the_partner_and_its_address(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_address(Some(address()));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        let event = EventEnvelope::new(
            &anonymous(),
            &PartnerPurged {
                partner_id: stored.id(),
                company_id: company.id(),
            },
        );

        repository
            .purge(&stored, &action(stored.id()), &[event], &nothing_open())
            .await
            .unwrap();

        assert!(
            repository
                .find_any(company.id(), stored.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            outbox_types(&pool)
                .await
                .contains(&"PartnerPurged".to_string())
        );
    }

    fn phone_set(numbers: &[(&str, Option<&str>, bool)]) -> PartnerPhones {
        PartnerPhones::new(
            numbers
                .iter()
                .map(|(number, label, is_main)| {
                    PartnerPhone::new(
                        Phone::new(number).unwrap(),
                        label.and_then(|label| PhoneLabel::new(label).unwrap()),
                        *is_main,
                    )
                })
                .collect(),
        )
        .unwrap()
    }

    fn numbers(partner: &Partner) -> Vec<String> {
        partner
            .phones()
            .as_slice()
            .iter()
            .map(|phone| phone.phone().as_str().to_string())
            .collect()
    }

    async fn stored_rows(pool: &PgPool, partner_id: Uuid) -> Vec<(i16, String, bool)> {
        sqlx::query_as(
            "SELECT position, phone, is_main FROM party.partner_phones
             WHERE partner_id = $1 ORDER BY position",
        )
        .bind(partner_id)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    async fn legacy_phone(pool: &PgPool, partner_id: Uuid) -> String {
        sqlx::query_scalar("SELECT phone FROM party.partners WHERE id = $1")
            .bind(partner_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn writes_the_phones_with_the_main_also_in_the_partner_and_replaces_the_set(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_phones(phone_set(&[
            ("(14) 3222-1111", Some("Fazenda"), false),
            ("(14) 98888-7777", Some("Celular"), true),
        ]));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();

        assert_eq!(
            stored_rows(&pool, stored.id()).await,
            [
                (1, "+5514988887777".to_string(), true),
                (2, "+551432221111".to_string(), false)
            ]
        );
        assert_eq!(legacy_phone(&pool, stored.id()).await, "+5514988887777");
        let loaded = repository
            .find_by_id(company.id(), stored.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loaded.phones(), stored.phones());
        assert_eq!(
            loaded.phones().others()[0].label().unwrap().as_str(),
            "Fazenda"
        );

        stored.change_phones(phone_set(&[
            ("(14) 3222-1111", None, true),
            ("(14) 3222-2222", None, false),
            ("(14) 3222-3333", None, false),
        ]));
        repository
            .save(&stored, stored.document(), &action(stored.id()))
            .await
            .unwrap();

        assert_eq!(
            stored_rows(&pool, stored.id()).await,
            [
                (1, "+551432221111".to_string(), true),
                (2, "+551432222222".to_string(), false),
                (3, "+551432223333".to_string(), false)
            ]
        );
        assert_eq!(legacy_phone(&pool, stored.id()).await, "+551432221111");
        assert_eq!(
            repository
                .find_by_id(company.id(), stored.id())
                .await
                .unwrap()
                .unwrap()
                .phones(),
            stored.phones()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_without_phone_rows_or_with_a_legacy_phone_changed_reads_the_legacy_phone_as_main(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_phones(phone_set(&[
            ("14988887771", Some("Celular"), true),
            ("14988887772", None, false),
            ("14988887773", None, false),
        ]));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();

        sqlx::query("UPDATE party.partners SET phone = '+5514988887773' WHERE id = $1")
            .bind(stored.id())
            .execute(&pool)
            .await
            .unwrap();
        let drifted = repository
            .find_by_id(company.id(), stored.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(numbers(&drifted), ["+5514988887773", "+5514988887772"]);
        assert_eq!(drifted.phones().main().unwrap().label(), None);

        sqlx::query("DELETE FROM party.partner_phones WHERE partner_id = $1")
            .bind(stored.id())
            .execute(&pool)
            .await
            .unwrap();
        let legacy = repository
            .find_any(company.id(), stored.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(numbers(&legacy), ["+5514988887773"]);
        assert!(legacy.phones().main().unwrap().is_main());
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_without_a_phone_is_stored_with_an_empty_legacy_column_and_read_back(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_phones(PartnerPhones::empty());

        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();

        assert!(stored_rows(&pool, stored.id()).await.is_empty());
        assert_eq!(legacy_phone(&pool, stored.id()).await, "");
        let loaded = repository
            .find_by_id(company.id(), stored.id())
            .await
            .unwrap()
            .unwrap();
        assert!(loaded.phones().is_empty());
        assert!(loaded.phone().is_none());

        stored
            .change_phone(Phone::new("14988887777").unwrap())
            .unwrap();
        repository
            .save(&stored, stored.document(), &action(stored.id()))
            .await
            .unwrap();
        assert_eq!(legacy_phone(&pool, stored.id()).await, "+5514988887777");

        stored.change_phones(PartnerPhones::empty());
        repository
            .save(&stored, stored.document(), &action(stored.id()))
            .await
            .unwrap();
        assert_eq!(legacy_phone(&pool, stored.id()).await, "");
        assert!(stored_rows(&pool, stored.id()).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn lists_every_partner_with_its_own_phones_and_finds_him_by_any_phone(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut joao = partner(company.id(), "João", "52998224725");
        joao.change_phones(phone_set(&[
            ("(14) 98888-7777", None, true),
            ("(18) 3222-1111", None, false),
        ]));
        let mut maria = partner(company.id(), "Maria", "11144477735");
        maria.change_phones(phone_set(&[("(11) 97777-6666", None, true)]));
        for stored in [&joao, &maria] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }

        let listed = repository
            .list(company.id(), &PartnerFilter::default(), &page())
            .await
            .unwrap()
            .items;
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].phones(), maria.phones());
        assert_eq!(listed[1].phones(), joao.phones());

        for (term, expected) in [
            ("1832", vec!["João"]),
            ("(18) 3222-1", vec!["João"]),
            ("+55 18 3222", vec!["João"]),
            ("5518 3222", vec!["João"]),
            ("1198", vec![]),
            ("1197", vec!["Maria"]),
            ("181", vec![]),
            ("32221111", vec![]),
        ] {
            assert_eq!(
                names(
                    &repository,
                    company.id(),
                    PartnerFilter {
                        partner_type: None,
                        search: PartnerSearch::new(term),
                        incomplete: None,
                        without_employees: None,
                    }
                )
                .await,
                expected,
                "{term}"
            );
        }
        let page = repository
            .list(
                company.id(),
                &PartnerFilter {
                    partner_type: None,
                    search: PartnerSearch::new("1832"),
                    incomplete: None,
                    without_employees: None,
                },
                &page(),
            )
            .await
            .unwrap();
        assert_eq!(page.total, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn another_company_never_sees_finds_or_changes_the_phones(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let other_owner = crate::application::usecases::fixtures::confirmed_user(
            "Carla",
            "carla@example.com",
            "+5514955555555",
            "39053344705",
        );
        PgUserRepository::new(pool.clone())
            .register(&other_owner, &action(other_owner.id()), &[])
            .await
            .unwrap();
        let other = Company::new(
            "Fazenda Outra",
            Document::new("11444777000161").unwrap(),
            shared_kernel::value_objects::CompanyKind::Farm,
            other_owner.id(),
        )
        .unwrap();
        PgCompanyRepository::new(pool.clone())
            .register(&other, &action(other.id()))
            .await
            .unwrap();
        let repository = PgPartnerRepository::new(pool.clone());
        let mut joao = partner(company.id(), "João", "52998224725");
        joao.change_phones(phone_set(&[("(14) 98888-7777", None, true)]));
        let mut pedro = partner(other.id(), "Pedro", "52998224725");
        pedro.change_phones(phone_set(&[
            ("(14) 98888-7777", None, true),
            ("(14) 3222-1111", None, false),
        ]));
        for stored in [&joao, &pedro] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }

        assert!(
            repository
                .find_any(other.id(), joao.id())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                PartnerFilter {
                    partner_type: None,
                    search: PartnerSearch::new("1432"),
                    incomplete: None,
                    without_employees: None,
                }
            )
            .await,
            Vec::<String>::new()
        );
        let mut forged = joao.clone();
        forged.change_phones(phone_set(&[("(14) 91111-1111", None, true)]));
        let forged = Partner::restore(PartnerRecord {
            id: joao.id(),
            company_id: other.id(),
            name: forged.name().to_string(),
            phones: forged.phones().clone(),
            document: forged.document().cloned(),
            several_cnpjs: false,
            person_kind: None,
            types: forged.types().to_vec(),
            state_registration: None,
            address: None,
            created_at: forged.created_at(),
            deleted_at: None,
        })
        .unwrap();
        assert!(
            repository
                .save(&forged, forged.document(), &action(joao.id()))
                .await
                .is_err()
        );
        assert_eq!(
            stored_rows(&pool, joao.id()).await,
            [(1, "+5514988887777".to_string(), true)]
        );
        assert_eq!(stored_rows(&pool, pedro.id()).await.len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn two_saves_at_once_leave_one_whole_set_with_one_main(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let stored = partner(company.id(), "João", "52998224725");
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        let mut first = stored.clone();
        first.change_phones(phone_set(&[
            ("14988887771", None, true),
            ("14988887772", None, false),
        ]));
        let mut second = stored.clone();
        second.change_phones(phone_set(&[
            ("14988887773", None, false),
            ("14988887774", None, true),
            ("14988887775", None, false),
        ]));

        let (first_action, second_action) = (action(stored.id()), action(stored.id()));
        let (a, b) = tokio::join!(
            repository.save(&first, first.document(), &first_action),
            repository.save(&second, second.document(), &second_action)
        );
        a.unwrap();
        b.unwrap();

        let rows: Vec<String> = stored_rows(&pool, stored.id())
            .await
            .into_iter()
            .map(|(_, phone, _)| phone)
            .collect();
        assert!(
            rows == numbers(&first) || rows == numbers(&second),
            "{rows:?}"
        );
        assert_eq!(legacy_phone(&pool, stored.id()).await, rows[0]);
    }

    #[sqlx::test(migrations = false)]
    async fn an_edit_is_a_conflict_when_anything_of_the_partner_changed_since_it_was_read(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let id = {
            let registered = partner(company.id(), "João", "52998224725");
            repository
                .register(&registered, &action(registered.id()))
                .await
                .unwrap();
            registered.id()
        };
        let edits: [fn(&mut Partner); 5] = [
            |partner| partner.rename("João da Silva").unwrap(),
            |partner| partner.change_phones(phone_set(&[("14988887771", None, true)])),
            |partner| partner.change_types(vec![PartnerType::Driver]).unwrap(),
            |partner| {
                partner.change_state_registration(Some(StateRegistration::new("ISENTO").unwrap()));
            },
            |partner| partner.change_address(Some(address())),
        ];

        for (index, edit) in edits.into_iter().enumerate() {
            let read = repository.find_by_id(company.id(), id).await.unwrap();
            let read = read.unwrap();
            let (mut first, mut late) = (read.clone(), read.clone());
            edit(&mut first);
            late.rename("Outro nome").unwrap();
            repository.update(&read, &first, &action(id)).await.unwrap();

            let refused = repository.update(&read, &late, &action(id)).await;

            assert!(
                matches!(refused, Err(RepositoryError::Conflict(_))),
                "edit {index}"
            );
            let stored = repository.find_by_id(company.id(), id).await.unwrap();
            assert_eq!(stored, Some(first), "edit {index}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn of_two_edits_at_once_one_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let registered = partner(company.id(), "João", "52998224725");
        let id = registered.id();
        repository.register(&registered, &action(id)).await.unwrap();
        let read = repository.find_by_id(company.id(), id).await.unwrap();
        let read = read.unwrap();
        let (mut named, mut placed) = (read.clone(), read.clone());
        named.rename("João da Silva").unwrap();
        placed.change_address(Some(address()));
        let (of_named, of_placed) = (action(id), action(id));

        let (one, other) = tokio::join!(
            repository.update(&read, &named, &of_named),
            repository.update(&read, &placed, &of_placed)
        );

        assert_ne!(one.is_ok(), other.is_ok());
        let kept = if one.is_ok() { named } else { placed };
        let stored = repository.find_by_id(company.id(), id).await.unwrap();
        assert_eq!(stored, Some(kept));
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_the_phones(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_phones(phone_set(&[
            ("14988887771", None, true),
            ("14988887772", Some("Casa"), false),
        ]));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();

        repository
            .purge(&stored, &action(stored.id()), &[], &nothing_open())
            .await
            .unwrap();

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM party.partner_phones")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_refused_inside_the_transaction_deletes_and_publishes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let stored = partner(company.id(), "João", "52998224725");
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        let published = outbox_types(&pool).await.len();
        let guard = std::sync::Arc::new(FakeOpenItems {
            title: true,
            ..FakeOpenItems::default()
        })
        .guard();

        let refused = repository
            .purge(&stored, &action(stored.id()), &[], &guard)
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "partner_has_open_items",
                ..
            }))
        ));
        let kept = repository
            .find_any(company.id(), stored.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(kept.phone(), stored.phone());
        assert_eq!(outbox_types(&pool).await.len(), published);
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_the_documents_and_their_addresses_of_that_partner_only(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let purged = partner(company.id(), "João", "52998224725");
        let kept = partner(company.id(), "Maria", "11144477735");
        for stored in [&purged, &kept] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }
        let mut documents = Vec::new();
        for (stored, ie, removed) in [
            (&purged, "123", false),
            (&purged, "456", true),
            (&kept, "789", false),
        ] {
            let document_id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO party.partner_documents
                   (id, company_id, partner_id, document, state_registration, created_at, removed_at)
                 VALUES ($1, $2, $3, $4, $5, now(), CASE WHEN $6 THEN now() END)",
            )
            .bind(document_id)
            .bind(stored.company_id())
            .bind(stored.id())
            .bind(stored.document().unwrap().as_str())
            .bind(ie)
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO party.partner_document_addresses
                   (document_id, company_id, street, number, district, city, city_code, state, zip)
                 VALUES ($1, $2, 'Rua', '1', 'Centro', 'Bauru', '3506003', 'SP', '17010000')",
            )
            .bind(document_id)
            .bind(stored.company_id())
            .execute(&pool)
            .await
            .unwrap();
            documents.push(document_id);
        }

        repository
            .purge(&purged, &action(purged.id()), &[], &nothing_open())
            .await
            .unwrap();

        let left: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM party.partner_documents")
            .fetch_all(&pool)
            .await
            .unwrap();
        let addresses: Vec<Uuid> =
            sqlx::query_scalar("SELECT document_id FROM party.partner_document_addresses")
                .fetch_all(&pool)
                .await
                .unwrap();
        let owners: Vec<Uuid> =
            sqlx::query_scalar("SELECT DISTINCT partner_id FROM party.partner_documents")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(owners, [kept.id()]);
        assert!(left.contains(&documents[2]));
        assert_eq!(addresses, [documents[2]]);
    }

    #[sqlx::test(migrations = false)]
    async fn purge_waits_for_the_partner_row_before_touching_the_phones(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut stored = partner(company.id(), "João", "52998224725");
        stored.change_phones(phone_set(&[
            ("14988887771", None, true),
            ("14988887772", None, false),
        ]));
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        let mut saving = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *saving)
            .await
            .unwrap();
        sqlx::query("UPDATE party.partners SET name = name WHERE id = $1")
            .bind(stored.id())
            .execute(&mut *saving)
            .await
            .unwrap();
        let purge_action = action(stored.id());
        let items = std::sync::Arc::new(FakeOpenItems::default());
        let guard = items.guard();

        let (purged, saved) = tokio::join!(
            repository.purge(&stored, &purge_action, &[], &guard),
            async {
                wait_for_a_row_lock_wait(&pool).await;
                assert!(items.asked().is_empty());
                sqlx::query("DELETE FROM party.partner_phones WHERE partner_id = $1")
                    .bind(stored.id())
                    .execute(&mut *saving)
                    .await?;
                saving.commit().await
            }
        );

        saved.unwrap();
        purged.unwrap();
        assert_eq!(items.asked(), [(company.id(), stored.id())]);
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM party.partner_phones")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }

    async fn stored_identity(pool: &PgPool, id: Uuid) -> (Option<String>, Option<String>) {
        sqlx::query_as("SELECT document, person_kind FROM party.partners WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn register_and_save_write_the_effective_kind_and_a_cleared_document_keeps_it(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let mut with = partner(company.id(), "Empresa", "11222333000181");
        repository
            .register(&with, &action(with.id()))
            .await
            .unwrap();
        assert_eq!(
            stored_identity(&pool, with.id()).await,
            (
                Some("11222333000181".to_string()),
                Some("company".to_string())
            )
        );

        let read = with.document().cloned();
        with.change_document(None, None).unwrap();
        repository
            .save(&with, read.as_ref(), &action(with.id()))
            .await
            .unwrap();

        assert_eq!(
            stored_identity(&pool, with.id()).await,
            (None, Some("company".to_string()))
        );
        let loaded = repository
            .find_by_id(company.id(), with.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loaded.document(), None);
        assert_eq!(loaded.person_kind(), PersonKind::Company);
    }

    #[sqlx::test(migrations = false)]
    async fn a_legacy_row_without_a_kind_reads_the_kind_of_its_document(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let stored = partner(company.id(), "João", "52998224725");
        repository
            .register(&stored, &action(stored.id()))
            .await
            .unwrap();
        sqlx::query("UPDATE party.partners SET person_kind = NULL WHERE id = $1")
            .bind(stored.id())
            .execute(&pool)
            .await
            .unwrap();

        let loaded = repository
            .find_by_id(company.id(), stored.id())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(loaded.person_kind(), PersonKind::Individual);
        assert_eq!(loaded.document(), stored.document());
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_with_several_cnpjs_is_not_listed_as_incomplete(pool: PgPool) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let several = partner(company.id(), "Cerealista Exemplo", "11444777000161");
        let mut without = partner(company.id(), "Sem Documento", "11144477735");
        without.change_document(None, None).unwrap();
        for stored in [&several, &without] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }
        sqlx::query(
            "INSERT INTO party.partner_documents (id, company_id, partner_id, document, created_at)
             VALUES ($1, $2, $3, '11444777000242', now())",
        )
        .bind(Uuid::now_v7())
        .bind(company.id())
        .bind(several.id())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE party.partners SET document = NULL WHERE id = $1")
            .bind(several.id())
            .execute(&pool)
            .await
            .unwrap();
        let filter = |incomplete| PartnerFilter {
            partner_type: None,
            search: None,
            incomplete: Some(incomplete),
            without_employees: None,
        };

        let loaded = repository
            .find_by_id(company.id(), several.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loaded.document(), None);
        assert!(!loaded.incomplete());
        assert_eq!(
            names(&repository, company.id(), filter(true)).await,
            ["Sem Documento"]
        );
        assert_eq!(
            names(&repository, company.id(), filter(false)).await,
            ["Cerealista Exemplo"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_incomplete_partners_and_never_finds_a_null_document_by_document(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = company(&pool).await;
        let repository = PgPartnerRepository::new(pool.clone());
        let complete = partner(company.id(), "Completo", "52998224725");
        let mut no_document = partner(company.id(), "Sem Documento", "11144477735");
        no_document.change_document(None, None).unwrap();
        let mut also_no_document = partner(company.id(), "Sem Documento Dois", "39053344705");
        also_no_document.change_document(None, None).unwrap();
        let mut no_phone = partner(company.id(), "Sem Telefone", "12345678909");
        no_phone.change_phones(PartnerPhones::empty());
        no_phone.change_types(vec![PartnerType::Carrier]).unwrap();
        for stored in [&complete, &no_document, &also_no_document, &no_phone] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }
        let filter = |incomplete, partner_type, search: Option<&str>| PartnerFilter {
            partner_type,
            search: search.and_then(PartnerSearch::new),
            incomplete,
            without_employees: None,
        };

        assert_eq!(
            names(&repository, company.id(), filter(Some(true), None, None)).await,
            ["Sem Telefone", "Sem Documento Dois", "Sem Documento"]
        );
        assert_eq!(
            names(&repository, company.id(), filter(Some(false), None, None)).await,
            ["Completo"]
        );
        assert_eq!(
            names(&repository, company.id(), filter(None, None, None))
                .await
                .len(),
            4
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                filter(Some(true), Some(PartnerType::Carrier), None)
            )
            .await,
            ["Sem Telefone"]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                filter(Some(true), None, Some("dois"))
            )
            .await,
            ["Sem Documento Dois"]
        );
        assert_eq!(
            names(
                &repository,
                company.id(),
                filter(None, None, Some("111.444"))
            )
            .await,
            Vec::<String>::new()
        );
        let counted = repository
            .list(company.id(), &filter(Some(true), None, None), &page())
            .await
            .unwrap()
            .total;
        assert_eq!(counted, 3);
        assert!(
            !repository
                .document_taken(company.id(), &Document::new("11144477735").unwrap(), None)
                .await
                .unwrap()
        );
    }
}
