use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::INBOX;
use crate::application::repositories::traits::company_fiscal_repository::{
    CompanyFiscalCounts, CompanyFiscalRepository,
};

pub struct PgCompanyFiscalRepository {
    pool: PgPool,
}

impl PgCompanyFiscalRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyFiscalRepository for PgCompanyFiscalRepository {
    async fn count(&self, company_id: Uuid) -> Result<CompanyFiscalCounts, RepositoryError> {
        let (
            profiles,
            product_taxes,
            tax_profiles,
            partner_tax_profiles,
            tax_rules,
            invoices,
            invoice_imports,
            invoice_import_idempotency,
            write_idempotency,
            number_voidings,
        ): (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM fiscal.profiles WHERE company_id = $1),
               (SELECT count(*) FROM fiscal.product_taxes WHERE company_id = $1),
               (SELECT count(*) FROM fiscal.customer_tax_profiles WHERE company_id = $1),
               (SELECT count(*) FROM fiscal.partner_tax_profiles WHERE company_id = $1),
               (SELECT count(*) FROM fiscal.tax_rules WHERE company_id = $1),
               (SELECT count(*) FROM fiscal.invoices WHERE company_id = $1),
               (SELECT count(*) FROM fiscal.invoice_imports WHERE company_id = $1),
               (SELECT count(*) FROM fiscal.invoice_import_idempotency WHERE company_id = $1),
               (SELECT count(*) FROM fiscal.write_idempotency WHERE company_id = $1),
               (SELECT count(*) FROM fiscal.number_voidings WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyFiscalCounts {
            profiles,
            product_taxes,
            tax_profiles,
            partner_tax_profiles,
            tax_rules,
            invoices,
            invoice_imports,
            invoice_import_idempotency,
            write_idempotency,
            number_voidings,
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        sqlx::query(
            "WITH idempotency AS (
               DELETE FROM fiscal.invoice_import_idempotency WHERE company_id = $1),
             keys AS (
               DELETE FROM fiscal.write_idempotency WHERE company_id = $1),
             voidings AS (
               DELETE FROM fiscal.number_voidings WHERE company_id = $1),
             tombstones AS (
               DELETE FROM fiscal.pending_object_deletions WHERE company_id = $1)
             DELETE FROM fiscal.invoice_imports WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM fiscal.invoices WHERE company_id = $1")
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM fiscal.tax_rule_versions WHERE company_id = $1")
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "WITH partners AS (DELETE FROM fiscal.partner_tax_profiles WHERE company_id = $1)
             DELETE FROM fiscal.tax_rules WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "WITH taxes AS (DELETE FROM fiscal.product_taxes WHERE company_id = $1),
                  profiles AS (DELETE FROM fiscal.profiles WHERE company_id = $1)
             DELETE FROM fiscal.customer_tax_profiles WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
    use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
    use crate::application::repositories::traits::invoice_repository::{
        InvoiceRepository, NewFile,
    };
    use crate::application::repositories::traits::partner_tax_profile_repository::PartnerTaxProfileRepository;
    use crate::application::repositories::traits::product_tax_repository::ProductTaxRepository;
    use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
    use crate::application::repositories::traits::tax_rule_repository::VersionChange;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, date, document, inbox as entry, product_tax, ready_profile,
        received, tax_profile, tax_rule,
    };
    use crate::enterprise::entities::invoice::{Invoice, IssuedDraft};
    use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;
    use crate::enterprise::entities::tax_rule::{TaxRuleVersion, VersionData};
    use crate::enterprise::value_objects::destination::Destination;
    use crate::enterprise::value_objects::invoice::FileKind;
    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
    use crate::infra::database::customer_tax_profile_repository::PgCustomerTaxProfileRepository;
    use crate::infra::database::fiscal_profile_repository::PgFiscalProfileRepository;
    use crate::infra::database::invoice_repository::PgInvoiceRepository;
    use crate::infra::database::partner_tax_profile_repository::PgPartnerTaxProfileRepository;
    use crate::infra::database::product_tax_repository::PgProductTaxRepository;
    use crate::infra::database::tax_rule_repository::PgTaxRuleRepository;
    use crate::infra::database::testing::{action, migrate};

    async fn fill(pool: &PgPool, company_id: Uuid) {
        let import_id = Uuid::now_v7();
        let file_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.invoice_imports
               (id, company_id, created_by_kind, created_by, status, created_at, expires_at)
             VALUES ($1, $2, 'user', $3, 'open', now(), now() + interval '1 day')",
        )
        .bind(import_id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "WITH file AS (
               INSERT INTO fiscal.invoice_import_files
                 (id, company_id, import_id, media, size_bytes, sha256, status, result_code,
                  created_at)
               VALUES ($1, $2, $3, 'pdf', 10, repeat('a', 64), 'analysed', 'pdf_pending', now()))
             INSERT INTO fiscal.invoice_import_idempotency
               (company_id, import_id, caller_kind, caller_id, key, request_hash, file_id, created_at)
             VALUES ($2, $3, 'user', $4, $5, repeat('a', 64), $1, now())",
        )
        .bind(file_id)
        .bind(company_id)
        .bind(import_id)
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.number_voidings
               (id, company_id, environment, series, first_number, last_number, year, reason,
                status, sent_at)
             VALUES (gen_random_uuid(), $1, 'homologation', 1, 3, 4, 2026,
                     'Números pulados no sistema', 'sending', now())",
        )
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.number_voidings
               (id, company_id, environment, series, first_number, last_number, year, reason,
                status, sent_at, code, message, protocol, registered_at, xml)
             VALUES (gen_random_uuid(), $1, 'production', 1, 3, 3, 2026,
                     'Número pulado no sistema', 'registered', now(), '102', 'Homologada',
                     '141260000000102', now(), '\\x3c612f3e')",
        )
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.write_idempotency
               (company_id, caller_kind, caller_id, key, request_hash, record_id, created_at)
             VALUES ($1, 'user', $2, $2, repeat('a', 64), $2, now())",
        )
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.pending_object_deletions (storage_key, company_id, reason, created_at)
             VALUES ('fiscal/' || $1 || '/' || $2, $1, 'batch_expiry', now())",
        )
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        PgFiscalProfileRepository::new(pool.clone())
            .save(&ready_profile(company_id), &action(company_id))
            .await
            .unwrap();
        let tax = product_tax(company_id, Uuid::now_v7());
        PgProductTaxRepository::new(pool.clone())
            .save(&tax, &action(tax.product_id()))
            .await
            .unwrap();
        let profile = tax_profile(company_id, "Cooperativa");
        PgCustomerTaxProfileRepository::new(pool.clone())
            .register(&profile, &action(profile.id()))
            .await
            .unwrap();
        let set = PartnerTaxProfile::new(company_id, Uuid::now_v7(), profile.id());
        PgPartnerTaxProfileRepository::new(pool.clone())
            .set(&set, &action(set.partner_id()))
            .await
            .unwrap();
        let rule = tax_rule(company_id, profile.id(), Destination::InState, None, "5101");
        let rules = PgTaxRuleRepository::new(pool.clone());
        rules.register(&rule, &action(rule.id())).await.unwrap();
        let later = TaxRuleVersion::new(
            company_id,
            rule.id(),
            VersionData {
                valid_from: Some("2099-01-01".parse().unwrap()),
                ..rule.version().unwrap().data()
            },
        )
        .unwrap();
        rules
            .change_version(VersionChange::Register(&later), &action(rule.id()))
            .await
            .unwrap();
        let issued = Invoice::issued(IssuedDraft {
            company_id,
            number: 1,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Cerealista Boa Safra Ltda".to_string(),
            recipient_document: document(FARMER_CPF),
            issued_on: date("2026-10-15"),
            total: 100,
            sale_id: Uuid::now_v7(),
            environment: NfeEnvironment::Homologation,
            tax_rule_id: rule.id(),
            additional_info: None,
        })
        .unwrap()
        .with_rule_version(rule.id(), 1);
        PgInvoiceRepository::new(pool.clone())
            .register_issued(&issued, 1, &action(issued.id()))
            .await
            .unwrap();
        let invoice = received(company_id, None);
        PgInvoiceRepository::new(pool.clone())
            .register_received(
                &invoice,
                &[NewFile {
                    kind: FileKind::ReceivedPdf,
                    bytes: b"%PDF".to_vec(),
                }],
                &action(invoice.id()),
                None,
            )
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn purges_every_fiscal_record_of_the_company_once_and_nothing_else(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCompanyFiscalRepository::new(pool.clone());
        let (company_id, other) = (Uuid::now_v7(), Uuid::now_v7());
        fill(&pool, company_id).await;
        fill(&pool, other).await;
        let event = entry("fiscal.CompanyPurged");

        let counts = repository.count(company_id).await.unwrap();
        assert_eq!(
            counts,
            CompanyFiscalCounts {
                profiles: 1,
                product_taxes: 1,
                tax_profiles: 1,
                partner_tax_profiles: 1,
                tax_rules: 1,
                invoices: 2,
                invoice_imports: 1,
                invoice_import_idempotency: 1,
                write_idempotency: 1,
                number_voidings: 2,
            }
        );
        let voidings = async || -> Vec<String> {
            sqlx::query_scalar(
                "SELECT v::text FROM fiscal.number_voidings v WHERE company_id = $1 ORDER BY id",
            )
            .bind(other)
            .fetch_all(&pool)
            .await
            .unwrap()
        };
        let untouched = voidings().await;
        assert!(
            repository
                .purge(company_id, &action(company_id), &event)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .purge(company_id, &action(company_id), &event)
                .await
                .unwrap()
        );

        assert!(repository.count(company_id).await.unwrap().is_empty());
        assert_eq!(repository.count(other).await.unwrap(), counts);
        assert_eq!(voidings().await, untouched);
        let files: i64 = sqlx::query_scalar("SELECT count(*) FROM fiscal.invoice_files")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(files, 1);
        let versions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.tax_rule_versions WHERE company_id = $1",
        )
        .bind(company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(versions, 0);
        let kept: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.tax_rule_versions WHERE company_id = $1",
        )
        .bind(other)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(kept, 2);
    }
}
