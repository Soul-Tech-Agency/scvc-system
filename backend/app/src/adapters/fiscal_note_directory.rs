use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::nfe::ContentDigest;
use sqlx::PgPool;
use uuid::Uuid;

/// `finance::FiscalNoteDirectory` over fiscal's public query (ADR 0016 Decision 6, slice S3):
/// the fiscal note of an access key, so an attached nota fiscal links to it.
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

    async fn sale_has_note(&self, company_id: Uuid, sale_id: Uuid) -> Result<bool, UseCaseError> {
        let notes =
            fiscal::active_issued_invoices_for_sales(&self.pool, company_id, &[sale_id]).await?;
        Ok(!notes.is_empty())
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
