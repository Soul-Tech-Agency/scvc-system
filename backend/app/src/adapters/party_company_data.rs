use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyCompanyData {
    pool: PgPool,
}

impl PartyCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for PartyCompanyData {
    fn folder(&self) -> &'static str {
        "companhia"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        Ok(ExportBatch::last(
            party::export_company(&self.pool, company_id).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::{company_of, partner_of, paths_of, sign_up, text_of};

    #[sqlx::test]
    async fn hands_the_company_files_at_once_in_its_folder(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let source = PartyCompanyData::new(pool);

        let first = source.files(company_id, FIRST_PAGE).await.unwrap();
        let second = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        assert_eq!(source.folder(), "companhia");
        assert!(!first.has_more);
        assert_eq!(
            paths_of(&first),
            [
                "companhia/companhia.csv",
                "companhia/membros.csv",
                "companhia/parceiros.csv",
                "companhia/documentos_fiscais.csv",
                "companhia/contas_de_pagamento_dos_parceiros.csv",
                "companhia/vinculos_entre_companhias.csv"
            ]
        );
        assert!(second.entries.is_empty() && !second.has_more);
    }

    #[sqlx::test]
    async fn hands_only_the_rows_of_the_company_asked_for(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_id = company_of(&pool, bruno, "11.444.777/0001-61").await;
        let own = partner_of(&pool, ana, company_id, "Parceiro Nosso", "111.444.777-35").await;
        let foreign = partner_of(&pool, bruno, other_id, "Parceiro Alheio", "529.982.247-25").await;
        let source = PartyCompanyData::new(pool);

        let batch = source.files(company_id, FIRST_PAGE).await.unwrap();

        let partners = text_of(&batch, "companhia/parceiros.csv");
        assert!(partners.contains(&own.to_string()) && partners.contains("Parceiro Nosso"));
        assert!(!partners.contains(&foreign.to_string()) && !partners.contains("Parceiro Alheio"));
        let company = text_of(&batch, "companhia/companhia.csv");
        assert!(company.contains(&company_id.to_string()));
        assert!(!company.contains(&other_id.to_string()));
        let members = text_of(&batch, "companhia/membros.csv");
        assert!(members.contains("ana@example.com"));
        assert!(!members.contains("bruno@example.com"));
    }
}
