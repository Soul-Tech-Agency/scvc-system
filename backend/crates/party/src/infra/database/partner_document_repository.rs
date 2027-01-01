use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::value_objects::{Address, Document, DocumentKind};
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::partner_repository::{AddressRow, types_of};
use crate::application::repositories::traits::partner_document_repository::{
    DocumentSummary, DocumentWriteKind, DocumentsWrite, PartnerDocumentRepository,
};
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::entities::partner_document::{PartnerDocument, PartnerDocumentRecord};
use crate::enterprise::entities::partner_documents::{DocumentMirror, MirrorAddress};
use crate::enterprise::value_objects::partner::person_kind::PersonKind;
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

macro_rules! select_documents {
    () => {
        "SELECT d.id, d.company_id, d.partner_id, d.unit_name, d.document, d.state_registration,
                d.created_at, d.removed_at, d.version,
                a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
         FROM party.partner_documents d
         LEFT JOIN party.partner_document_addresses a
           ON a.document_id = d.id AND a.company_id = d.company_id"
    };
}

macro_rules! display_order {
    () => {
        " ORDER BY d.unit_name COLLATE \"C\" ASC NULLS LAST, d.document COLLATE \"C\", d.id"
    };
}
pub(super) use display_order;

macro_rules! holder_of {
    ($length:literal) => {
        concat!(
            "SELECT partner_id FROM party.partner_documents
             WHERE company_id = $1 AND document = $2 AND removed_at IS NULL
               AND length(document) = ",
            $length,
            " AND partner_id <> $3
             UNION ALL
             SELECT id FROM party.partners
             WHERE company_id = $1 AND document = $2 AND deleted_at IS NULL AND id <> $3
             LIMIT 1"
        )
    };
}

pub(super) fn holder_sql(document: &Document) -> &'static str {
    match document.kind() {
        DocumentKind::Cnpj => holder_of!(14),
        DocumentKind::Cpf => holder_of!(11),
    }
}

const ROOT_OF_PARTNER: &str = "UPDATE party.partners p
   SET document_root = COALESCE(
     (SELECT CASE WHEN length(d.document) = 14 THEN left(d.document, 8) ELSE d.document END
      FROM party.partner_documents d
      WHERE d.company_id = p.company_id AND d.partner_id = p.id AND d.removed_at IS NULL
      LIMIT 1),
     CASE WHEN length(p.document) = 14 THEN left(p.document, 8) ELSE p.document END)
 WHERE p.company_id = $1 AND p.id = $2";

#[derive(sqlx::FromRow)]
struct DocumentRow {
    id: Uuid,
    company_id: Uuid,
    partner_id: Uuid,
    unit_name: Option<String>,
    document: String,
    state_registration: Option<String>,
    created_at: DateTime<Utc>,
    removed_at: Option<DateTime<Utc>>,
    version: i64,
    #[sqlx(flatten)]
    address: AddressRow,
}

impl DocumentRow {
    fn into_document(self) -> Result<PartnerDocument, RepositoryError> {
        PartnerDocument::restore(PartnerDocumentRecord {
            id: self.id,
            company_id: self.company_id,
            partner_id: self.partner_id,
            unit_name: self.unit_name,
            document: Document::new(&self.document).map_err(corrupt)?,
            state_registration: self
                .state_registration
                .as_deref()
                .map(StateRegistration::new)
                .transpose()
                .map_err(corrupt)?,
            address: self.address.into_address()?,
            created_at: self.created_at,
            removed_at: self.removed_at,
            version: self.version,
        })
        .map_err(corrupt)
    }
}

async fn active_documents(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<Vec<PartnerDocument>, RepositoryError> {
    sqlx::query_as::<_, DocumentRow>(concat!(
        select_documents!(),
        " WHERE d.company_id = $1 AND d.partner_id = $2 AND d.removed_at IS NULL",
        display_order!(),
        " FOR UPDATE OF d"
    ))
    .bind(company_id)
    .bind(partner_id)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(DocumentRow::into_document)
    .collect()
}

async fn claim(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_id: Uuid,
    document: &Document,
) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "party.partner_document:{company_id}:{}",
            document.as_str()
        ))
        .execute(&mut *conn)
        .await?;
    let holder: Option<Uuid> = sqlx::query_scalar(holder_sql(document))
        .bind(company_id)
        .bind(document.as_str())
        .bind(partner_id)
        .fetch_optional(&mut *conn)
        .await?;
    if holder.is_some() {
        return Err(RepositoryError::Conflict(
            "party.partner_documents.document".to_string(),
        ));
    }
    Ok(())
}

async fn write_document_address(
    conn: &mut PgConnection,
    company_id: Uuid,
    document_id: Uuid,
    address: Option<&Address>,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "DELETE FROM party.partner_document_addresses WHERE company_id = $1 AND document_id = $2",
    )
    .bind(company_id)
    .bind(document_id)
    .execute(&mut *conn)
    .await?;
    let Some(address) = address else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO party.partner_document_addresses
           (document_id, company_id, street, number, complement, district, city, city_code, state, zip)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(document_id)
    .bind(company_id)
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
    Ok(())
}

async fn insert_document(
    conn: &mut PgConnection,
    document: &PartnerDocument,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO party.partner_documents
           (id, company_id, partner_id, unit_name, document, state_registration, created_at,
            removed_at, version)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(document.id())
    .bind(document.company_id())
    .bind(document.partner_id())
    .bind(document.unit_name())
    .bind(document.document().as_str())
    .bind(document.state_registration().map(StateRegistration::as_str))
    .bind(document.created_at())
    .bind(document.removed_at())
    .bind(document.version())
    .execute(&mut *conn)
    .await?;
    write_document_address(
        conn,
        document.company_id(),
        document.id(),
        document.address(),
    )
    .await
}

async fn update_document(
    conn: &mut PgConnection,
    document: &PartnerDocument,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE party.partner_documents SET
           unit_name = $4, document = $5, state_registration = $6, removed_at = $7,
           version = version + 1
         WHERE company_id = $1 AND partner_id = $2 AND id = $3 AND version = $8",
    )
    .bind(document.company_id())
    .bind(document.partner_id())
    .bind(document.id())
    .bind(document.unit_name())
    .bind(document.document().as_str())
    .bind(document.state_registration().map(StateRegistration::as_str))
    .bind(document.removed_at())
    .bind(document.version())
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(RepositoryError::Conflict(
            "party.partner_documents.version".to_string(),
        ));
    }
    write_document_address(
        conn,
        document.company_id(),
        document.id(),
        document.address(),
    )
    .await
}

async fn update_root(conn: &mut PgConnection, partner: &Partner) -> Result<(), RepositoryError> {
    sqlx::query(ROOT_OF_PARTNER)
        .bind(partner.company_id())
        .bind(partner.id())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// The only document takes the partner's address just when this write changed it: the partner keeps
/// the address of a removed document, which isn't the one of the document that stayed.
pub(super) async fn sync_documents(
    conn: &mut PgConnection,
    partner: &Partner,
    new_address: bool,
    several_open: bool,
) -> Result<(), RepositoryError> {
    let active = active_documents(conn, partner.company_id(), partner.id()).await?;
    if let Some(deleted_at) = partner.deleted_at() {
        sqlx::query(
            "UPDATE party.partner_documents SET removed_at = $3, version = version + 1
             WHERE company_id = $1 AND partner_id = $2 AND removed_at IS NULL",
        )
        .bind(partner.company_id())
        .bind(partner.id())
        .bind(deleted_at)
        .execute(&mut *conn)
        .await?;
        return update_root(conn, partner).await;
    }
    match (partner.document(), active.as_slice()) {
        (Some(document), []) => {
            claim(conn, partner.company_id(), partner.id(), document).await?;
            let created = PartnerDocument::new(
                partner.company_id(),
                partner.id(),
                crate::enterprise::entities::partner_document::DocumentFields {
                    unit_name: None,
                    document: document.clone(),
                    state_registration: partner.state_registration().cloned(),
                    address: partner.address().cloned(),
                },
            );
            insert_document(conn, &created).await?;
        }
        (Some(document), [only]) => {
            let mut fields = only.fields().clone();
            fields.document = document.clone();
            fields.state_registration = partner.state_registration().cloned();
            if new_address {
                fields.address = partner.address().cloned();
            }
            if &fields != only.fields() {
                if only.document() != document {
                    claim(conn, partner.company_id(), partner.id(), document).await?;
                    if several_open && let Some(kept) = only.kept_as_removed() {
                        insert_document(conn, &kept).await?;
                    }
                }
                let mut changed = only.clone();
                changed.change(fields);
                update_document(conn, &changed).await?;
            }
        }
        (None, [only]) => {
            let mut removed = only.clone();
            removed.remove();
            update_document(conn, &removed).await?;
        }
        _ => {}
    }
    update_root(conn, partner).await
}

async fn write_mirror(
    conn: &mut PgConnection,
    partner: &Partner,
    mirror: &DocumentMirror,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE party.partners SET document = $3, state_registration = $4,
           person_kind = COALESCE($5, person_kind)
         WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL",
    )
    .bind(partner.company_id())
    .bind(partner.id())
    .bind(mirror.document.as_ref().map(Document::as_str))
    .bind(
        mirror
            .state_registration
            .as_ref()
            .map(StateRegistration::as_str),
    )
    .bind(
        mirror
            .document
            .as_ref()
            .map(|document| PersonKind::of(document).as_str()),
    )
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(RepositoryError::Conflict("party.partners".to_string()));
    }
    match &mirror.address {
        MirrorAddress::Keep => {}
        MirrorAddress::Set(None) => {
            sqlx::query("DELETE FROM party.partner_addresses WHERE partner_id = $1")
                .bind(partner.id())
                .execute(&mut *conn)
                .await?;
        }
        MirrorAddress::Set(Some(address)) => {
            sqlx::query(
                "INSERT INTO party.partner_addresses
                   (partner_id, street, number, complement, district, city, city_code, state, zip)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                 ON CONFLICT (partner_id) DO UPDATE SET
                   street = EXCLUDED.street, number = EXCLUDED.number,
                   complement = EXCLUDED.complement, district = EXCLUDED.district,
                   city = EXCLUDED.city, city_code = EXCLUDED.city_code,
                   state = EXCLUDED.state, zip = EXCLUDED.zip",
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
        }
    }
    update_root(conn, partner).await
}

pub struct PgPartnerDocumentRepository {
    pool: PgPool,
}

impl PgPartnerDocumentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PartnerDocumentRepository for PgPartnerDocumentRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerDocument>, RepositoryError> {
        sqlx::query_as::<_, DocumentRow>(concat!(
            select_documents!(),
            " WHERE d.company_id = $1 AND d.partner_id = $2 AND d.removed_at IS NULL AND d.id = $3"
        ))
        .bind(company_id)
        .bind(partner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(DocumentRow::into_document)
        .transpose()
    }

    async fn list_by_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        include_removed: bool,
    ) -> Result<Vec<PartnerDocument>, RepositoryError> {
        sqlx::query_as::<_, DocumentRow>(concat!(
            select_documents!(),
            " WHERE d.company_id = $1 AND d.partner_id = $2 AND ($3 OR d.removed_at IS NULL)",
            display_order!()
        ))
        .bind(company_id)
        .bind(partner_id)
        .bind(include_removed)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DocumentRow::into_document)
        .collect()
    }

    async fn summaries(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        document_prefix: Option<&str>,
    ) -> Result<HashMap<Uuid, DocumentSummary>, RepositoryError> {
        if partner_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query_as::<_, DocumentRow>(concat!(
            select_documents!(),
            " WHERE d.company_id = $1 AND d.partner_id = ANY($2) AND d.removed_at IS NULL",
            display_order!()
        ))
        .bind(company_id)
        .bind(partner_ids)
        .fetch_all(&self.pool)
        .await?;
        let mut summaries: HashMap<Uuid, DocumentSummary> = partner_ids
            .iter()
            .map(|id| {
                (
                    *id,
                    DocumentSummary {
                        count: 0,
                        matched: None,
                    },
                )
            })
            .collect();
        for row in rows {
            let document = row.into_document()?;
            let Some(summary) = summaries.get_mut(&document.partner_id()) else {
                continue;
            };
            summary.count += 1;
            if summary.matched.is_none()
                && document_prefix
                    .is_some_and(|prefix| document.document().as_str().starts_with(prefix))
            {
                summary.matched = Some(document);
            }
        }
        Ok(summaries)
    }

    async fn holder(
        &self,
        company_id: Uuid,
        document: &Document,
        except_partner: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(holder_sql(document))
            .bind(company_id)
            .bind(document.as_str())
            .bind(except_partner)
            .fetch_optional(&self.pool)
            .await?)
    }

    async fn write(&self, write: DocumentsWrite<'_>) -> Result<(), RepositoryError> {
        let partner = write.partner;
        let mut tx = self.pool.begin().await?;
        let types: Option<Vec<String>> = sqlx::query_scalar(
            "SELECT types FROM party.partners
             WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL FOR UPDATE",
        )
        .bind(partner.company_id())
        .bind(partner.id())
        .fetch_optional(&mut *tx)
        .await?;
        if types.is_none_or(|types| types != types_of(partner)) {
            return Err(RepositoryError::Conflict("party.partners".to_string()));
        }
        let mut seen: Vec<(Uuid, i64)> =
            active_documents(&mut tx, partner.company_id(), partner.id())
                .await?
                .iter()
                .map(|document| (document.id(), document.version()))
                .collect();
        seen.sort();
        if seen != write.seen {
            return Err(RepositoryError::Conflict(
                "party.partner_documents".to_string(),
            ));
        }
        if write.document.is_active() {
            claim(
                &mut tx,
                partner.company_id(),
                partner.id(),
                write.document.document(),
            )
            .await?;
        }
        match write.kind {
            DocumentWriteKind::Insert => insert_document(&mut tx, write.document).await?,
            DocumentWriteKind::Update => update_document(&mut tx, write.document).await?,
            DocumentWriteKind::Renumber(kept) => {
                update_document(&mut tx, write.document).await?;
                insert_document(&mut tx, kept).await?;
            }
        }
        write_mirror(&mut tx, partner, write.mirror).await?;
        outbox::enqueue(&mut tx, write.action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::testing::migrate;

    async fn company(pool: &PgPool, document: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES ($1, 'Cerealista', $2, 'grain_merchant', 1, now())",
        )
        .bind(id)
        .bind(document)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn partner(pool: &PgPool, company_id: Uuid) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.partners
               (id, company_id, name, normalized_name, phone, person_kind, types, created_at)
             VALUES ($1, $2, 'Frangos', 'frangos', '', 'company', ARRAY['customer'], now())",
        )
        .bind(id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn document(
        pool: &PgPool,
        (company_id, partner_id): (Uuid, Uuid),
        value: &str,
        unit_name: Option<&str>,
        removed: bool,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.partner_documents
               (id, company_id, partner_id, unit_name, document, state_registration, created_at, removed_at)
             VALUES ($1, $2, $3, $4, $5, '110042490114', now(), CASE WHEN $6 THEN now() END)",
        )
        .bind(id)
        .bind(company_id)
        .bind(partner_id)
        .bind(unit_name)
        .bind(value)
        .bind(removed)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn address(pool: &PgPool, company_id: Uuid, document_id: Uuid) {
        sqlx::query(
            "INSERT INTO party.partner_document_addresses
               (document_id, company_id, street, number, district, city, city_code, state, zip)
             VALUES ($1, $2, 'Rua A', '10', 'Centro', 'Bauru', '3506003', 'SP', '17010000')",
        )
        .bind(document_id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
    }

    fn values(documents: &[PartnerDocument]) -> Vec<&str> {
        documents.iter().map(|d| d.document().as_str()).collect()
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_active_documents_by_unit_name_then_document(pool: PgPool) {
        migrate(&pool).await;
        let company_id = company(&pool, "11222333000181").await;
        let owner = (company_id, partner(&pool, company_id).await);
        document(&pool, owner, "11444777000242", None, false).await;
        document(&pool, owner, "11444777000161", None, false).await;
        document(&pool, owner, "11444777000323", Some("Unidade Norte"), false).await;
        document(&pool, owner, "11444777000404", Some("Fazenda A"), false).await;
        document(&pool, owner, "11444777000595", None, true).await;
        let repository = PgPartnerDocumentRepository::new(pool.clone());

        let listed = repository
            .list_by_partner(owner.0, owner.1, false)
            .await
            .unwrap();

        assert_eq!(
            values(&listed),
            [
                "11444777000404",
                "11444777000323",
                "11444777000161",
                "11444777000242"
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_without_documents_lists_none(pool: PgPool) {
        migrate(&pool).await;
        let company_id = company(&pool, "11222333000181").await;
        let partner_id = partner(&pool, company_id).await;
        let repository = PgPartnerDocumentRepository::new(pool.clone());

        assert!(
            repository
                .list_by_partner(company_id, partner_id, false)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn reads_the_document_with_its_ie_and_address(pool: PgPool) {
        migrate(&pool).await;
        let company_id = company(&pool, "11222333000181").await;
        let owner = (company_id, partner(&pool, company_id).await);
        let id = document(&pool, owner, "11444777000161", Some("Matriz"), false).await;
        address(&pool, company_id, id).await;
        let repository = PgPartnerDocumentRepository::new(pool.clone());

        let found = repository
            .find_by_id(owner.0, owner.1, id)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(found.unit_name(), Some("Matriz"));
        assert_eq!(found.root(), "11444777");
        assert_eq!(
            found.state_registration().map(StateRegistration::as_str),
            Some("110042490114")
        );
        assert_eq!(found.address().unwrap().city(), "Bauru");
        assert_eq!(found.version(), 0);
    }

    #[sqlx::test(migrations = false)]
    async fn finds_no_removed_document(pool: PgPool) {
        migrate(&pool).await;
        let company_id = company(&pool, "11222333000181").await;
        let owner = (company_id, partner(&pool, company_id).await);
        let id = document(&pool, owner, "11444777000161", None, true).await;
        let repository = PgPartnerDocumentRepository::new(pool.clone());

        assert!(
            repository
                .find_by_id(owner.0, owner.1, id)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn finds_a_document_only_through_its_own_partner_and_company(pool: PgPool) {
        migrate(&pool).await;
        let company_id = company(&pool, "11222333000181").await;
        let other_company = company(&pool, "11444777000161").await;
        let owner = (company_id, partner(&pool, company_id).await);
        let sibling = partner(&pool, company_id).await;
        let foreign = (other_company, partner(&pool, other_company).await);
        let id = document(&pool, owner, "11444777000161", None, false).await;
        document(&pool, foreign, "11444777000242", None, false).await;
        let repository = PgPartnerDocumentRepository::new(pool.clone());

        assert!(
            repository
                .find_by_id(company_id, sibling, id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .find_by_id(other_company, owner.1, id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .list_by_partner(other_company, owner.1, false)
                .await
                .unwrap()
                .is_empty()
        );
    }

    mod writes {
        use shared_kernel::events::ActionPerformed;
        use shared_kernel::value_objects::{AddressFields, Document, PartnerType};

        use super::super::*;
        use crate::application::repositories::traits::partner_document_repository::{
            DocumentWriteKind, DocumentsWrite,
        };
        use crate::application::repositories::traits::partner_repository::{
            PartnerFilter, PartnerRepository, PartnerSearch,
        };
        use crate::application::usecases::fixtures::{anonymous, nothing_open, partner};
        use crate::enterprise::entities::partner_document::DocumentFields;
        use crate::enterprise::entities::partner_documents::PartnerDocuments;
        use crate::infra::database::partner_repository::PgPartnerRepository;
        use crate::infra::database::queries::{find_fiscal_documents, find_partners_for_print};
        use crate::infra::database::testing::migrate;

        fn action(id: Uuid) -> ActionPerformed {
            ActionPerformed::new(
                &anonymous(),
                "party.partner_document.test",
                "partner_document",
                id,
            )
        }

        fn mirror_of(
            partner: &crate::enterprise::entities::partner::Partner,
        ) -> crate::enterprise::entities::partner_documents::DocumentMirror {
            crate::enterprise::entities::partner_documents::DocumentMirror {
                document: partner.document().cloned(),
                state_registration: partner.state_registration().cloned(),
                address: partner.address().map_or(
                    crate::enterprise::entities::partner_documents::MirrorAddress::Keep,
                    |address| {
                        crate::enterprise::entities::partner_documents::MirrorAddress::Set(Some(
                            address.clone(),
                        ))
                    },
                ),
            }
        }

        async fn company(pool: &PgPool, document: &str) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO party.companies (id, name, document, kind, version, created_at)
                 VALUES ($1, 'Cerealista', $2, 'grain_merchant', 1, now())",
            )
            .bind(id)
            .bind(document)
            .execute(pool)
            .await
            .unwrap();
            id
        }

        fn address(city: &str) -> Address {
            Address::new(AddressFields {
                street: "Rua A".to_string(),
                number: "1".to_string(),
                complement: None,
                district: "Centro".to_string(),
                city: city.to_string(),
                city_code: "3506003".to_string(),
                state: "SP".to_string(),
                zip: "17010000".to_string(),
            })
            .unwrap()
        }

        async fn all_documents(
            pool: &PgPool,
            partner_id: Uuid,
        ) -> Vec<(String, Option<String>, bool, i64)> {
            sqlx::query_as(
                "SELECT document, state_registration, removed_at IS NULL, version
                 FROM party.partner_documents WHERE partner_id = $1 ORDER BY created_at, id",
            )
            .bind(partner_id)
            .fetch_all(pool)
            .await
            .unwrap()
        }

        async fn root(pool: &PgPool, partner_id: Uuid) -> Option<String> {
            sqlx::query_scalar("SELECT document_root FROM party.partners WHERE id = $1")
                .bind(partner_id)
                .fetch_one(pool)
                .await
                .unwrap()
        }

        #[sqlx::test(migrations = false)]
        async fn registering_a_partner_with_a_document_creates_its_document(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let mut joao = partner(company_id, "João", "52998224725");
            joao.change_address(Some(address("Bauru")));

            partners.register(&joao, &action(joao.id())).await.unwrap();

            let listed = PgPartnerDocumentRepository::new(pool.clone())
                .list_by_partner(company_id, joao.id(), false)
                .await
                .unwrap();
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].document().as_str(), "52998224725");
            assert_eq!(listed[0].address().unwrap().city(), "Bauru");
            assert_eq!(root(&pool, joao.id()).await.as_deref(), Some("52998224725"));
        }

        #[sqlx::test(migrations = false)]
        async fn saving_a_partner_keeps_its_only_document_in_sync(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let mut joao = partner(company_id, "João", "52998224725");
            partners.register(&joao, &action(joao.id())).await.unwrap();
            let id = PgPartnerDocumentRepository::new(pool.clone())
                .list_by_partner(company_id, joao.id(), false)
                .await
                .unwrap()[0]
                .id();

            let read = joao.document().cloned();
            joao.change_document(Some(Document::new("11144477735").unwrap()), None)
                .unwrap();
            joao.change_state_registration(Some(StateRegistration::new("123").unwrap()));
            joao.change_address(Some(address("Marília")));
            partners
                .save(&joao, read.as_ref(), &action(joao.id()))
                .await
                .unwrap();
            joao.rename("João Silva").unwrap();
            partners
                .save(&joao, joao.document(), &action(joao.id()))
                .await
                .unwrap();

            let listed = PgPartnerDocumentRepository::new(pool.clone())
                .list_by_partner(company_id, joao.id(), true)
                .await
                .unwrap();
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].id(), id);
            assert_eq!(listed[0].document().as_str(), "11144477735");
            assert_eq!(listed[0].state_registration().unwrap().as_str(), "123");
            assert_eq!(listed[0].address().unwrap().city(), "Marília");
            assert_eq!(listed[0].version(), 1);
        }

        #[sqlx::test(migrations = false)]
        async fn clearing_the_partner_document_removes_its_document_and_root(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let mut joao = partner(company_id, "João", "52998224725");
            partners.register(&joao, &action(joao.id())).await.unwrap();

            let read = joao.document().cloned();
            joao.change_document(None, None).unwrap();
            partners
                .save(&joao, read.as_ref(), &action(joao.id()))
                .await
                .unwrap();

            assert_eq!(
                all_documents(&pool, joao.id()).await,
                [("52998224725".to_string(), None, false, 1)]
            );
            assert_eq!(root(&pool, joao.id()).await, None);
        }

        #[sqlx::test(migrations = false)]
        async fn removing_the_partner_removes_its_documents_at_the_same_time(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let mut joao = partner(company_id, "João", "52998224725");
            partners.register(&joao, &action(joao.id())).await.unwrap();

            joao.remove();
            partners
                .save(&joao, joao.document(), &action(joao.id()))
                .await
                .unwrap();

            let removed_at: Option<DateTime<Utc>> = sqlx::query_scalar(
                "SELECT removed_at FROM party.partner_documents WHERE partner_id = $1",
            )
            .bind(joao.id())
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(
                removed_at.map(|at| at.timestamp_micros()),
                joao.deleted_at().map(|at| at.timestamp_micros())
            );
            assert_eq!(root(&pool, joao.id()).await.as_deref(), Some("52998224725"));
        }

        #[sqlx::test(migrations = false)]
        async fn a_second_cnpj_written_clears_the_mirror_and_keeps_the_root(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let mut frangos = partner(company_id, "Frangos", "11444777000161");
            partners
                .register(&frangos, &action(frangos.id()))
                .await
                .unwrap();
            let mut set = PartnerDocuments::new(
                company_id,
                frangos.id(),
                documents
                    .list_by_partner(company_id, frangos.id(), false)
                    .await
                    .unwrap(),
            );
            let first_seen = set.seen();
            let second = set
                .register(
                    DocumentFields {
                        unit_name: None,
                        document: Document::new("11444777000242").unwrap(),
                        state_registration: None,
                        address: None,
                    },
                    true,
                )
                .unwrap();
            frangos.apply_mirror(&set.mirror());

            documents
                .write(DocumentsWrite {
                    partner: &frangos,
                    seen: first_seen.clone(),
                    mirror: &mirror_of(&frangos),
                    document: &second,
                    kind: DocumentWriteKind::Insert,
                    action: &action(second.id()),
                })
                .await
                .unwrap();

            let stored = partners
                .find_by_id(company_id, frangos.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(stored.document(), None);
            assert_eq!(stored.state_registration(), None);
            assert_eq!(root(&pool, frangos.id()).await.as_deref(), Some("11444777"));
            assert_eq!(
                documents
                    .list_by_partner(company_id, frangos.id(), false)
                    .await
                    .unwrap()
                    .len(),
                2
            );
            let audited: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert!(audited >= 1);
        }

        #[sqlx::test(migrations = false)]
        async fn a_write_seeing_a_stale_count_is_a_conflict(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let frangos = partner(company_id, "Frangos", "11444777000161");
            partners
                .register(&frangos, &action(frangos.id()))
                .await
                .unwrap();
            let mut set = PartnerDocuments::new(company_id, frangos.id(), Vec::new());
            let late = set
                .register(
                    DocumentFields {
                        unit_name: None,
                        document: Document::new("11444777000242").unwrap(),
                        state_registration: None,
                        address: None,
                    },
                    false,
                )
                .unwrap();

            let result = documents
                .write(DocumentsWrite {
                    partner: &frangos,
                    seen: Vec::new(),
                    mirror: &mirror_of(&frangos),
                    document: &late,
                    kind: DocumentWriteKind::Insert,
                    action: &action(late.id()),
                })
                .await;

            assert!(matches!(result, Err(RepositoryError::Conflict(_))));
            assert_eq!(all_documents(&pool, frangos.id()).await.len(), 1);
        }

        #[sqlx::test(migrations = false)]
        async fn a_document_another_partner_holds_is_a_conflict_on_write(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let holder = partner(company_id, "Frangos", "11444777000161");
            partners
                .register(&holder, &action(holder.id()))
                .await
                .unwrap();
            let mut other = partner(company_id, "Outro", "52998224725");
            other.change_document(None, None).unwrap();
            partners
                .register(&other, &action(other.id()))
                .await
                .unwrap();
            let mut set = PartnerDocuments::new(company_id, other.id(), Vec::new());
            let taken = set
                .register(
                    DocumentFields {
                        unit_name: None,
                        document: Document::new("11444777000161").unwrap(),
                        state_registration: None,
                        address: None,
                    },
                    false,
                )
                .unwrap();
            other.apply_mirror(&set.mirror());

            let result = documents
                .write(DocumentsWrite {
                    partner: &other,
                    seen: Vec::new(),
                    mirror: &mirror_of(&other),
                    document: &taken,
                    kind: DocumentWriteKind::Insert,
                    action: &action(taken.id()),
                })
                .await;

            assert!(matches!(result, Err(RepositoryError::Conflict(_))));
            assert_eq!(
                documents
                    .holder(company_id, taken.document(), other.id())
                    .await
                    .unwrap(),
                Some(holder.id())
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_document_only_in_the_documents_is_taken_and_found_by_search(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let frangos = partner(company_id, "Frangos", "11444777000161");
            partners
                .register(&frangos, &action(frangos.id()))
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO party.partner_documents
                   (id, company_id, partner_id, unit_name, document, created_at)
                 VALUES ($1, $2, $3, 'Unidade Sul', '11444777000242', now())",
            )
            .bind(Uuid::now_v7())
            .bind(company_id)
            .bind(frangos.id())
            .execute(&pool)
            .await
            .unwrap();
            let second = Document::new("11444777000242").unwrap();

            assert!(
                partners
                    .document_taken(company_id, &second, None)
                    .await
                    .unwrap()
            );
            assert!(
                !partners
                    .document_taken(company_id, &second, Some(frangos.id()))
                    .await
                    .unwrap()
            );
            let page = partners
                .list(
                    company_id,
                    &PartnerFilter {
                        search: PartnerSearch::new("11.444.777/0002"),
                        ..PartnerFilter::default()
                    },
                    &shared_kernel::PageRequest::new(None, None).unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(page.items.len(), 1);
            let summaries = documents
                .summaries(company_id, &[frangos.id()], Some("114447770002"))
                .await
                .unwrap();
            let summary = &summaries[&frangos.id()];
            assert_eq!(summary.count, 2);
            assert_eq!(
                summary
                    .matched
                    .as_ref()
                    .map(|document| document.unit_name()),
                Some(Some("Unidade Sul"))
            );
        }

        fn cnpj_fields(document: &str) -> DocumentFields {
            DocumentFields {
                unit_name: None,
                document: Document::new(document).unwrap(),
                state_registration: None,
                address: None,
            }
        }

        async fn bare_partner(
            pool: &PgPool,
            partners: &PgPartnerRepository,
            company_id: Uuid,
            name: &str,
        ) -> crate::enterprise::entities::partner::Partner {
            let mut bare = partner(company_id, name, "52998224725");
            bare.change_document(None, None).unwrap();
            partners.register(&bare, &action(bare.id())).await.unwrap();
            assert!(all_documents(pool, bare.id()).await.is_empty());
            bare
        }

        fn insert_of(
            partner: &crate::enterprise::entities::partner::Partner,
            document: &str,
        ) -> (
            crate::enterprise::entities::partner::Partner,
            crate::enterprise::entities::partner_document::PartnerDocument,
        ) {
            let mut set = PartnerDocuments::new(partner.company_id(), partner.id(), Vec::new());
            let created = set.register(cnpj_fields(document), false).unwrap();
            let mut mirrored = partner.clone();
            mirrored.apply_mirror(&set.mirror());
            (mirrored, created)
        }

        async fn change_documents(
            pool: &PgPool,
            company_id: Uuid,
            partner_id: Uuid,
            kind: DocumentWriteKind<'_>,
            change: impl FnOnce(&mut PartnerDocuments) -> PartnerDocument,
        ) {
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let mut changed = PgPartnerRepository::new(pool.clone())
                .find_by_id(company_id, partner_id)
                .await
                .unwrap()
                .unwrap();
            let active = documents
                .list_by_partner(company_id, partner_id, false)
                .await
                .unwrap();
            let mut set = PartnerDocuments::new(company_id, partner_id, active);
            let seen = set.seen();
            let document = change(&mut set);
            changed.apply_mirror(&set.mirror());
            documents
                .write(DocumentsWrite {
                    partner: &changed,
                    seen,
                    mirror: &set.mirror(),
                    document: &document,
                    kind,
                    action: &action(document.id()),
                })
                .await
                .unwrap();
        }

        async fn active_documents_of(pool: &PgPool, partner_id: Uuid) -> Vec<String> {
            all_documents(pool, partner_id)
                .await
                .into_iter()
                .filter(|(_, _, active, _)| *active)
                .map(|(document, ..)| document)
                .collect()
        }

        #[sqlx::test(migrations = false)]
        async fn a_partner_save_read_before_a_cnpj_was_added_is_a_conflict_and_keeps_both(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let read = partner(company_id, "Cerealista Exemplo", "11444777000161");
            partners.register(&read, &action(read.id())).await.unwrap();
            change_documents(
                &pool,
                company_id,
                read.id(),
                DocumentWriteKind::Insert,
                |set| set.register(cnpj_fields("11444777000242"), true).unwrap(),
            )
            .await;

            let mut stale = read.clone();
            stale.rename("Outro nome").unwrap();
            let saved = partners
                .save(&stale, read.document(), &action(read.id()))
                .await;
            let mut gone = read.clone();
            gone.remove();
            let removed = partners
                .save(&gone, read.document(), &action(read.id()))
                .await;

            assert!(matches!(saved, Err(RepositoryError::Conflict(_))));
            assert!(matches!(removed, Err(RepositoryError::Conflict(_))));
            let kept = partners
                .find_by_id(company_id, read.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(kept.name(), "Cerealista Exemplo");
            assert_eq!(kept.document(), None);
            assert_eq!(
                active_documents_of(&pool, read.id()).await,
                ["11444777000161", "11444777000242"]
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_cnpj_written_after_the_partner_became_a_carrier_is_a_conflict(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let read = partner(company_id, "Cerealista Exemplo", "11444777000161");
            partners.register(&read, &action(read.id())).await.unwrap();
            let active = documents
                .list_by_partner(company_id, read.id(), false)
                .await
                .unwrap();
            let mut set = PartnerDocuments::new(company_id, read.id(), active);
            let seen = set.seen();
            let second = set.register(cnpj_fields("11444777000242"), true).unwrap();
            let mut mirrored = read.clone();
            mirrored.apply_mirror(&set.mirror());
            let mut carrier = read.clone();
            carrier
                .change_types(vec![PartnerType::Producer, PartnerType::Carrier])
                .unwrap();
            partners
                .save(&carrier, carrier.document(), &action(carrier.id()))
                .await
                .unwrap();

            let late = documents
                .write(DocumentsWrite {
                    partner: &mirrored,
                    seen,
                    mirror: &set.mirror(),
                    document: &second,
                    kind: DocumentWriteKind::Insert,
                    action: &action(second.id()),
                })
                .await;

            assert!(matches!(late, Err(RepositoryError::Conflict(_))));
            assert_eq!(
                active_documents_of(&pool, read.id()).await,
                ["11444777000161"]
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_partner_save_read_before_one_of_two_cnpjs_left_is_a_conflict_and_keeps_the_last(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let stored = partner(company_id, "Cerealista Exemplo", "11444777000161");
            partners
                .register(&stored, &action(stored.id()))
                .await
                .unwrap();
            change_documents(
                &pool,
                company_id,
                stored.id(),
                DocumentWriteKind::Insert,
                |set| set.register(cnpj_fields("11444777000242"), true).unwrap(),
            )
            .await;
            let mut several = partners
                .find_by_id(company_id, stored.id())
                .await
                .unwrap()
                .unwrap();
            several.rename("Cerealista Exemplo SA").unwrap();
            partners
                .save(&several, several.document(), &action(stored.id()))
                .await
                .unwrap();
            assert_eq!(
                active_documents_of(&pool, stored.id()).await,
                ["11444777000161", "11444777000242"]
            );

            change_documents(
                &pool,
                company_id,
                stored.id(),
                DocumentWriteKind::Update,
                |set| set.remove(set.active()[0].id()).unwrap(),
            )
            .await;
            several.rename("Outro nome").unwrap();
            let result = partners
                .save(&several, several.document(), &action(stored.id()))
                .await;

            assert!(matches!(result, Err(RepositoryError::Conflict(_))));
            let kept = partners
                .find_by_id(company_id, stored.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(kept.name(), "Cerealista Exemplo SA");
            assert_eq!(kept.document().unwrap().as_str(), "11444777000242");
            assert_eq!(
                active_documents_of(&pool, stored.id()).await,
                ["11444777000242"]
            );
        }

        #[sqlx::test(migrations = false)]
        async fn a_corrected_number_stays_removed_with_the_id_of_the_document_in_use(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let stored = partner(company_id, "Loja Exemplo", "11444777000161");
            PgPartnerRepository::new(pool.clone())
                .register(&stored, &action(stored.id()))
                .await
                .unwrap();
            change_documents(
                &pool,
                company_id,
                stored.id(),
                DocumentWriteKind::Insert,
                |set| set.register(cnpj_fields("11444777000242"), true).unwrap(),
            )
            .await;
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let active = documents
                .list_by_partner(company_id, stored.id(), false)
                .await
                .unwrap();
            let [branch, other] = [active[0].id(), active[1].id()];

            for number in ["11444777000323", "11444777000404"] {
                let kept = documents
                    .find_by_id(company_id, stored.id(), branch)
                    .await
                    .unwrap()
                    .unwrap()
                    .kept_as_removed()
                    .unwrap();
                change_documents(
                    &pool,
                    company_id,
                    stored.id(),
                    DocumentWriteKind::Renumber(&kept),
                    |set| {
                        set.update(branch, cnpj_fields(number)).unwrap();
                        set.find(branch).cloned().unwrap()
                    },
                )
                .await;
            }
            change_documents(
                &pool,
                company_id,
                stored.id(),
                DocumentWriteKind::Update,
                |set| set.remove(other).unwrap(),
            )
            .await;

            let read: Vec<(String, Uuid, bool)> =
                find_fiscal_documents(&pool, company_id, &[stored.id()])
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|found| (found.document.as_str().to_string(), found.id, found.removed))
                    .collect();
            assert_eq!(
                read,
                [
                    ("11444777000161".to_string(), branch, true),
                    ("11444777000242".to_string(), other, true),
                    ("11444777000323".to_string(), branch, true),
                    ("11444777000404".to_string(), branch, false),
                ]
            );
        }

        #[sqlx::test(migrations = false)]
        async fn the_only_cnpj_corrected_on_the_partner_leaves_the_old_one_and_keeps_the_address(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let mut stored = partner(company_id, "Loja Exemplo", "11444777000161");
            stored.change_address(Some(address("Bauru")));
            PgPartnerRepository::new(pool.clone())
                .register(&stored, &action(stored.id()))
                .await
                .unwrap();
            sqlx::query("DELETE FROM party.partner_document_addresses")
                .execute(&pool)
                .await
                .unwrap();
            stored
                .change_document(Some(Document::new("11444777000242").unwrap()), None)
                .unwrap();

            let mut conn = pool.acquire().await.unwrap();
            sync_documents(&mut conn, &stored, false, true)
                .await
                .unwrap();

            assert_eq!(
                all_documents(&pool, stored.id()).await,
                [
                    ("11444777000242".to_string(), None, true, 1),
                    ("11444777000161".to_string(), None, false, 0),
                ]
            );
            assert_eq!(
                cities_of(&pool, company_id, stored.id()).await,
                ["Bauru", "Bauru"]
            );
        }

        async fn cities_of(pool: &PgPool, company_id: Uuid, partner_id: Uuid) -> Vec<String> {
            let fiscal = find_fiscal_documents(pool, company_id, &[partner_id])
                .await
                .unwrap()
                .into_iter()
                .find(|document| !document.removed)
                .unwrap();
            let printed = find_partners_for_print(pool, company_id, &[partner_id])
                .await
                .unwrap()
                .remove(0);
            [fiscal.address, printed.address]
                .into_iter()
                .flatten()
                .map(|address| address.city().to_string())
                .collect()
        }

        #[sqlx::test(migrations = false)]
        async fn the_cnpj_that_stayed_takes_the_partners_address_only_when_an_edit_changes_it(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let mut stored = partner(company_id, "Loja Exemplo", "11444777000161");
            stored.change_address(Some(address("Bauru")));
            partners
                .register(&stored, &action(stored.id()))
                .await
                .unwrap();
            change_documents(
                &pool,
                company_id,
                stored.id(),
                DocumentWriteKind::Insert,
                |set| set.register(cnpj_fields("11444777000242"), true).unwrap(),
            )
            .await;
            change_documents(
                &pool,
                company_id,
                stored.id(),
                DocumentWriteKind::Update,
                |set| set.remove(set.active()[0].id()).unwrap(),
            )
            .await;
            assert_eq!(
                active_documents_of(&pool, stored.id()).await,
                ["11444777000242"]
            );
            let mut left = partners
                .find_by_id(company_id, stored.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(left.address().unwrap().city(), "Bauru");

            left.rename("Loja Exemplo SA").unwrap();
            partners
                .save(&left, left.document(), &action(left.id()))
                .await
                .unwrap();
            let same_address = cities_of(&pool, company_id, left.id()).await;
            left.change_address(Some(address("Marília")));
            partners
                .save(&left, left.document(), &action(left.id()))
                .await
                .unwrap();
            let new_address = cities_of(&pool, company_id, left.id()).await;
            left.change_address(None);
            partners
                .save(&left, left.document(), &action(left.id()))
                .await
                .unwrap();
            let no_address = cities_of(&pool, company_id, left.id()).await;

            assert!(same_address.is_empty(), "{same_address:?}");
            assert_eq!(new_address, ["Marília", "Marília"]);
            assert!(no_address.is_empty(), "{no_address:?}");
        }

        #[sqlx::test(migrations = false)]
        async fn two_partners_writing_the_same_cnpj_at_once_leave_one_holder(pool: PgPool) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let first = bare_partner(&pool, &partners, company_id, "Primeiro").await;
            let second = bare_partner(&pool, &partners, company_id, "Segundo").await;
            let (first_mirrored, first_document) = insert_of(&first, "11444777000161");
            let (second_mirrored, second_document) = insert_of(&second, "11444777000161");

            let (first_action, second_action) =
                (action(first_document.id()), action(second_document.id()));
            let (first_mirror, second_mirror) =
                (mirror_of(&first_mirrored), mirror_of(&second_mirrored));
            let (one, two) = tokio::join!(
                documents.write(DocumentsWrite {
                    partner: &first_mirrored,
                    seen: Vec::new(),
                    mirror: &first_mirror,
                    document: &first_document,
                    kind: DocumentWriteKind::Insert,
                    action: &first_action,
                }),
                documents.write(DocumentsWrite {
                    partner: &second_mirrored,
                    seen: Vec::new(),
                    mirror: &second_mirror,
                    document: &second_document,
                    kind: DocumentWriteKind::Insert,
                    action: &second_action,
                }),
            );

            assert_eq!(
                [one.is_ok(), two.is_ok()].iter().filter(|ok| **ok).count(),
                1
            );
            let failed = one.err().or(two.err()).unwrap();
            assert!(matches!(failed, RepositoryError::Conflict(_)));
            let holders: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM party.partner_documents
                 WHERE company_id = $1 AND document = '11444777000161' AND removed_at IS NULL",
            )
            .bind(company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            let mirrors: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM party.partners
                 WHERE company_id = $1 AND document = '11444777000161'",
            )
            .bind(company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!((holders, mirrors), (1, 1));
        }

        #[sqlx::test(migrations = false)]
        async fn a_document_write_and_a_partner_register_of_the_same_cnpj_leave_one_holder(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let bare = bare_partner(&pool, &partners, company_id, "Sem documento").await;
            let (mirrored, created) = insert_of(&bare, "11444777000161");
            let rival = partner(company_id, "Rival", "11444777000161");

            let (document_action, rival_action) = (action(created.id()), action(rival.id()));
            let written_mirror = mirror_of(&mirrored);
            let (written, registered) = tokio::join!(
                documents.write(DocumentsWrite {
                    partner: &mirrored,
                    seen: Vec::new(),
                    mirror: &written_mirror,
                    document: &created,
                    kind: DocumentWriteKind::Insert,
                    action: &document_action,
                }),
                partners.register(&rival, &rival_action),
            );

            assert_eq!(
                [written.is_ok(), registered.is_ok()]
                    .iter()
                    .filter(|ok| **ok)
                    .count(),
                1
            );
            let holders: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM party.partner_documents
                 WHERE company_id = $1 AND document = '11444777000161' AND removed_at IS NULL",
            )
            .bind(company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(holders, 1);
        }

        #[sqlx::test(migrations = false)]
        async fn a_partner_save_that_added_the_document_makes_a_stale_insert_a_conflict(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let bare = bare_partner(&pool, &partners, company_id, "Sem documento").await;
            let (mirrored, created) = insert_of(&bare, "11444777000242");
            let mut saved = bare.clone();
            saved
                .change_document(Some(Document::new("11444777000161").unwrap()), None)
                .unwrap();
            partners
                .save(&saved, bare.document(), &action(saved.id()))
                .await
                .unwrap();

            let result = documents
                .write(DocumentsWrite {
                    partner: &mirrored,
                    seen: Vec::new(),
                    mirror: &mirror_of(&mirrored),
                    document: &created,
                    kind: DocumentWriteKind::Insert,
                    action: &action(created.id()),
                })
                .await;

            assert!(matches!(result, Err(RepositoryError::Conflict(_))));
            let kept = all_documents(&pool, bare.id()).await;
            assert_eq!(kept.len(), 1);
            assert_eq!(kept[0].0, "11444777000161");
        }

        #[sqlx::test(migrations = false)]
        async fn a_partner_save_that_changed_the_document_makes_a_stale_update_a_conflict(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let stored = partner(company_id, "João", "11444777000161");
            partners
                .register(&stored, &action(stored.id()))
                .await
                .unwrap();
            let loaded = documents
                .list_by_partner(company_id, stored.id(), false)
                .await
                .unwrap()
                .remove(0);
            let mut saved = stored.clone();
            saved
                .change_document(Some(Document::new("11444777000242").unwrap()), None)
                .unwrap();
            partners
                .save(&saved, stored.document(), &action(saved.id()))
                .await
                .unwrap();
            let mut set = PartnerDocuments::new(company_id, stored.id(), vec![loaded.clone()]);
            let mut fields = loaded.fields().clone();
            fields.state_registration = Some(
                crate::enterprise::value_objects::partner::state_registration::StateRegistration::new(
                    "123",
                )
                .unwrap(),
            );
            set.update(loaded.id(), fields).unwrap();
            let stale = set.find(loaded.id()).cloned().unwrap();
            let mut mirrored = stored.clone();
            mirrored.apply_mirror(&set.mirror());

            let result = documents
                .write(DocumentsWrite {
                    partner: &mirrored,
                    seen: vec![(loaded.id(), loaded.version())],
                    mirror: &mirror_of(&mirrored),
                    document: &stale,
                    kind: DocumentWriteKind::Update,
                    action: &action(stale.id()),
                })
                .await;

            assert!(matches!(result, Err(RepositoryError::Conflict(_))));
            let rows = all_documents(&pool, stored.id()).await;
            assert_eq!(rows[0].0, "11444777000242");
            assert_eq!(rows[0].1, None);
        }

        #[sqlx::test(migrations = false)]
        async fn a_stale_document_removal_is_a_conflict_and_keeps_a_partner_address_saved_after_the_read(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let documents = PgPartnerDocumentRepository::new(pool.clone());
            let mut stored = partner(company_id, "João", "11444777000161");
            stored.change_address(Some(address("Bauru")));
            partners
                .register(&stored, &action(stored.id()))
                .await
                .unwrap();
            let read = stored.clone();
            let loaded = documents
                .list_by_partner(company_id, stored.id(), false)
                .await
                .unwrap();
            let mut edited = stored.clone();
            edited.change_address(Some(address("Marília")));
            partners
                .save(&edited, edited.document(), &action(edited.id()))
                .await
                .unwrap();
            let read_seen: Vec<(Uuid, i64)> = loaded
                .iter()
                .map(|document| (document.id(), document.version()))
                .collect();
            let mut set = PartnerDocuments::new(company_id, stored.id(), loaded);
            let removed = set.remove(set.active()[0].id()).unwrap();
            let mut mirrored = read.clone();
            mirrored.apply_mirror(&set.mirror());

            let result = documents
                .write(DocumentsWrite {
                    partner: &mirrored,
                    seen: read_seen.clone(),
                    mirror: &mirror_of(&mirrored),
                    document: &removed,
                    kind: DocumentWriteKind::Update,
                    action: &action(removed.id()),
                })
                .await;
            assert!(matches!(result, Err(RepositoryError::Conflict(_))));

            let city: String = sqlx::query_scalar(
                "SELECT city FROM party.partner_addresses WHERE partner_id = $1",
            )
            .bind(stored.id())
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(city, "Marília");
        }

        #[sqlx::test(migrations = false)]
        async fn purging_a_partner_deletes_its_active_and_removed_documents_and_their_addresses(
            pool: PgPool,
        ) {
            migrate(&pool).await;
            let company_id = company(&pool, "11222333000181").await;
            let partners = PgPartnerRepository::new(pool.clone());
            let mut gone = partner(company_id, "João", "11444777000161");
            gone.change_address(Some(address("Bauru")));
            partners.register(&gone, &action(gone.id())).await.unwrap();
            let kept = partner(company_id, "Maria", "52998224725");
            partners.register(&kept, &action(kept.id())).await.unwrap();
            sqlx::query(
                "INSERT INTO party.partner_documents
                   (id, company_id, partner_id, document, created_at, removed_at)
                 VALUES ($1, $2, $3, '11444777000242', now(), now())",
            )
            .bind(Uuid::now_v7())
            .bind(company_id)
            .bind(gone.id())
            .execute(&pool)
            .await
            .unwrap();
            let mut removed = gone.clone();
            removed.remove();
            partners
                .save(&removed, removed.document(), &action(gone.id()))
                .await
                .unwrap();

            partners
                .purge(&removed, &action(gone.id()), &[], &nothing_open())
                .await
                .unwrap();

            assert!(all_documents(&pool, gone.id()).await.is_empty());
            let addresses: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM party.partner_document_addresses WHERE company_id = $1",
            )
            .bind(company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(addresses, 0);
            assert_eq!(all_documents(&pool, kept.id()).await.len(), 1);
        }
    }
}
