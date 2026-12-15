use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::value_objects::Document;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::partner_repository::AddressRow;
use crate::application::repositories::traits::partner_document_repository::PartnerDocumentRepository;
use crate::enterprise::entities::partner_document::{PartnerDocument, PartnerDocumentRecord};
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

macro_rules! select_documents {
    () => {
        "SELECT d.id, d.company_id, d.partner_id, d.unit_name, d.document, d.state_registration,
                d.created_at, d.removed_at, d.version,
                a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
         FROM party.partner_documents d
         LEFT JOIN party.partner_document_addresses a
           ON a.document_id = d.id AND a.company_id = d.company_id
         WHERE d.company_id = $1 AND d.partner_id = $2 AND d.removed_at IS NULL"
    };
}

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
        sqlx::query_as::<_, DocumentRow>(concat!(select_documents!(), " AND d.id = $3"))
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
    ) -> Result<Vec<PartnerDocument>, RepositoryError> {
        sqlx::query_as::<_, DocumentRow>(concat!(
            select_documents!(),
            " ORDER BY d.unit_name ASC NULLS LAST, d.document, d.id"
        ))
        .bind(company_id)
        .bind(partner_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DocumentRow::into_document)
        .collect()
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

        let listed = repository.list_by_partner(owner.0, owner.1).await.unwrap();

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
                .list_by_partner(company_id, partner_id)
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
                .list_by_partner(other_company, owner.1)
                .await
                .unwrap()
                .is_empty()
        );
    }
}
