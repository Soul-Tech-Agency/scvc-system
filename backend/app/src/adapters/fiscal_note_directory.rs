use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::nfe::ContentDigest;
use shared_kernel::value_objects::Document;
use sqlx::PgPool;
use uuid::Uuid;

/// `finance::FiscalNoteDirectory` over fiscal's public queries: the fiscal note of an access key, so
/// an attached nota fiscal links to it (ADR 0016 Decision 6, slice S3), and the notes issued for
/// sales, without the test ones. It is also `party::FiscalNoteDirectory`: whether a note to a CNPJ
/// is still being sent.
pub struct FiscalNoteDirectory {
    pool: PgPool,
}

impl FiscalNoteDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl finance::FiscalNoteDirectory for FiscalNoteDirectory {
    async fn by_access_key(
        &self,
        company_id: Uuid,
        access_key: &str,
    ) -> Result<Option<finance::FiscalNoteRef>, UseCaseError> {
        let notes = fiscal::find_fiscal_notes_by_access_key(
            &self.pool,
            company_id,
            &[access_key.to_string()],
        )
        .await?;
        Ok(notes.into_iter().next().map(|note| finance::FiscalNoteRef {
            invoice_id: note.invoice_id,
            direction: note.direction,
            active: note.active,
            content_digest: note.signed_digest.as_deref().and_then(ContentDigest::parse),
        }))
    }

    async fn sale_notes(
        &self,
        company_id: Uuid,
        sale_ids: &[Uuid],
    ) -> Result<Vec<finance::SaleNote>, UseCaseError> {
        let notes =
            fiscal::active_issued_invoices_for_sales(&self.pool, company_id, sale_ids).await?;
        Ok(notes
            .into_iter()
            .filter(|note| note.environment == fiscal::NfeEnvironment::Production)
            .map(|note| finance::SaleNote {
                invoice_id: note.invoice_id,
                number: note.number,
                processing: note.status == fiscal::IssueStatus::Processing,
            })
            .collect())
    }
}

#[async_trait]
impl party::FiscalNoteDirectory for FiscalNoteDirectory {
    async fn is_being_sent_to(
        &self,
        company_id: Uuid,
        document: &Document,
    ) -> Result<bool, UseCaseError> {
        fiscal::is_note_being_sent_to(&self.pool, company_id, document).await
    }
}

#[cfg(test)]
mod tests {
    use finance::FiscalNoteDirectory as _;
    use shared_kernel::nfe::check_digit;

    use super::*;

    fn key(number: u32) -> String {
        let body = format!("41261045723174000110550010{number:08}1{number:08}");
        let digit = check_digit(body.as_bytes());
        format!("{body}{digit}")
    }

    async fn seed_received_note(pool: &PgPool, company_id: Uuid, access_key: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, access_key, number, series, issuer_document,
                issuer_name, issued_on, total, created_at)
             VALUES ($1, $2, 'received', 'nfe', $3, '1', '1', '11222333000181', 'Fornecedor',
                     DATE '2026-10-10', 1000, now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(access_key)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn seed_issued_note(pool: &PgPool, company_id: Uuid, sale_id: Uuid) -> Uuid {
        let (profile_id, rule_id, id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO fiscal.customer_tax_profiles (id, company_id, name, created_at)
             VALUES ($1, $2, 'Contribuinte', now())",
        )
        .bind(profile_id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
                created_at)
             VALUES ($1, $2, 'Venda', 'sale', $3, 'in_state', 'Venda', '5101', '{}'::jsonb, now())",
        )
        .bind(rule_id)
        .bind(company_id)
        .bind(profile_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.tax_rule_versions
               (id, company_id, rule_id, nature, cfop, taxes, additional_info, created_at)
             SELECT id, company_id, id, nature, cfop, taxes, additional_info, created_at
             FROM fiscal.tax_rules",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
                issued_on, total, created_at, environment)
             VALUES ($1, $2, 'issued', 'nfe', '10', '1', '11222333000181', 'Cerealista',
                     DATE '2026-12-01', 100, now(), 'production')",
        )
        .bind(id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
                tax_rule_version_id)
             VALUES ($1, $2, 'processing', 'production', $3, now(), $3)",
        )
        .bind(id)
        .bind(sale_id)
        .bind(rule_id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn a_sale_has_a_note_while_one_is_processing_or_authorized_in_its_company(pool: PgPool) {
        fiscal::migrate(&pool).await.unwrap();
        let (company, sale) = (Uuid::now_v7(), Uuid::now_v7());
        let note = seed_issued_note(&pool, company, sale).await;
        let directory = FiscalNoteDirectory::new(pool.clone());

        for (status, processing) in [
            ("processing", Some(true)),
            ("rejected", None),
            ("denied", None),
            ("canceled", None),
            ("authorized", Some(false)),
        ] {
            sqlx::query("UPDATE fiscal.issued_invoices SET status = $2 WHERE invoice_id = $1")
                .bind(note)
                .bind(status)
                .execute(&pool)
                .await
                .unwrap();
            let expected: Vec<finance::SaleNote> = processing
                .map(|processing| finance::SaleNote {
                    invoice_id: note,
                    number: "10".to_string(),
                    processing,
                })
                .into_iter()
                .collect();
            let found = directory.sale_notes(company, &[sale]).await.unwrap();
            assert_eq!(found, expected, "{status}");
        }
        for (company_id, sale_id) in [(Uuid::now_v7(), sale), (company, Uuid::now_v7())] {
            let found = directory.sale_notes(company_id, &[sale_id]).await.unwrap();
            assert!(found.is_empty());
        }
    }

    #[sqlx::test]
    async fn a_test_note_is_no_note_of_the_sale(pool: PgPool) {
        fiscal::migrate(&pool).await.unwrap();
        let (company, sale) = (Uuid::now_v7(), Uuid::now_v7());
        let note = seed_issued_note(&pool, company, sale).await;
        for table in [
            "UPDATE fiscal.issued_invoices SET environment = 'homologation' WHERE invoice_id = $1",
            "UPDATE fiscal.invoices SET environment = 'homologation' WHERE id = $1",
        ] {
            sqlx::query(table).bind(note).execute(&pool).await.unwrap();
        }

        let found = FiscalNoteDirectory::new(pool)
            .sale_notes(company, &[sale])
            .await
            .unwrap();

        assert!(found.is_empty());
    }

    #[sqlx::test]
    async fn the_note_of_a_key_is_found_for_its_company_and_not_for_another(pool: PgPool) {
        fiscal::migrate(&pool).await.unwrap();
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let held = key(1);
        let invoice = seed_received_note(&pool, company, &held).await;
        let directory = FiscalNoteDirectory::new(pool);

        let own = directory.by_access_key(company, &held).await.unwrap();
        let elsewhere = directory.by_access_key(other, &held).await.unwrap();
        let unknown = directory.by_access_key(company, &key(2)).await.unwrap();

        let own = own.unwrap();
        assert_eq!(own.invoice_id, invoice);
        assert_eq!(own.direction, "received");
        assert!(own.active);
        assert!(elsewhere.is_none());
        assert!(unknown.is_none());
    }
}
