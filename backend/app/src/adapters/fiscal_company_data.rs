use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FiscalCompanyData {
    pool: PgPool,
}

impl FiscalCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for FiscalCompanyData {
    fn folder(&self) -> &'static str {
        "fiscal"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        let (entries, has_more) = fiscal::export_company_page(&self.pool, company_id, page).await?;
        Ok(ExportBatch { entries, has_more })
    }
}

#[cfg(test)]
mod tests {
    use data_export::FIRST_PAGE;

    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_the_fiscal_files_page_by_page_in_its_folder(pool: PgPool) {
        fiscal::migrate(&pool).await.unwrap();
        let source = FiscalCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "fiscal");
        assert!(!batch.has_more);
        assert!(!batch.entries.is_empty());
        assert!(
            paths_of(&batch)
                .iter()
                .all(|path| path.starts_with("fiscal/"))
        );
    }

    async fn received_notes(pool: &PgPool, company_id: Uuid, count: i32, issuer: &str) {
        sqlx::query(
            "WITH made AS (
               INSERT INTO fiscal.invoices
                 (id, company_id, direction, kind, access_key, number, series, issuer_document,
                  issuer_name, issued_on, total, created_at)
               SELECT gen_random_uuid(), $1, 'received', 'nfe', lpad(n::text, 44, '0'), n::text, '1',
                      '11222333000181', $3, DATE '2026-10-10', 1000, now()
               FROM generate_series(1, $2) n
               RETURNING id, number
             )
             INSERT INTO fiscal.invoice_files (invoice_id, kind, content_type, size, sha256, content)
             SELECT id, kind, 'application/octet-stream', 10, repeat('a', 64),
                    convert_to('note ' || number, 'UTF8')
             FROM made, (VALUES ('received_xml'), ('received_pdf')) AS k(kind)",
        )
        .bind(company_id)
        .bind(count)
        .bind(issuer)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn hands_the_tables_first_then_the_notes_of_the_company_in_bounded_pages(pool: PgPool) {
        fiscal::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        received_notes(&pool, company_id, 51, "Fornecedor Nosso").await;
        received_notes(&pool, Uuid::now_v7(), 3, "Fornecedor Alheio").await;
        let source = FiscalCompanyData::new(pool);

        let mut pages = Vec::new();
        for page in FIRST_PAGE.. {
            let batch = source.files(company_id, page).await.unwrap();
            let done = !batch.has_more;
            pages.push(batch);
            if done || page > 10 {
                break;
            }
        }

        assert_eq!(pages.len(), 3);
        assert!(pages[0].has_more && pages[1].has_more && !pages[2].has_more);
        let tables = paths_of(&pages[0]);
        assert!(tables.contains(&"fiscal/notas.csv".to_string()));
        assert!(tables.iter().all(|path| !path.starts_with("fiscal/notas/")));
        assert_eq!(paths_of(&pages[1]).len(), 100);
        assert_eq!(paths_of(&pages[2]).len(), 2);
        let mut notes: Vec<String> = pages[1..].iter().flat_map(paths_of).collect();
        notes.sort();
        notes.dedup();
        assert_eq!(notes.len(), 102);
        assert!(
            notes
                .iter()
                .all(|path| path.starts_with("fiscal/notas/recebidas/"))
        );
        let listing = text_of(&pages[0], "fiscal/notas.csv");
        assert!(listing.contains("Fornecedor Nosso") && !listing.contains("Fornecedor Alheio"));
    }
}
