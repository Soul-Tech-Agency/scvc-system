use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct AuditCompanyData {
    pool: PgPool,
}

impl AuditCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for AuditCompanyData {
    fn folder(&self) -> &'static str {
        "auditoria"
    }

    async fn count_rows(&self, company_id: Uuid) -> Result<i64, UseCaseError> {
        Ok(audit::count_export_rows(&self.pool, company_id).await?)
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        let (entries, has_more) = audit::export_company_page(&self.pool, company_id, page).await?;
        Ok(ExportBatch { entries, has_more })
    }
}

#[cfg(test)]
mod tests {
    use data_export::FIRST_PAGE;

    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_the_change_records_page_by_page_in_its_folder(pool: PgPool) {
        audit::migrate(&pool).await.unwrap();
        let source = AuditCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "auditoria");
        assert!(!batch.has_more);
        assert_eq!(paths_of(&batch), ["auditoria/alteracoes.csv"]);
    }

    async fn change_record(pool: &PgPool, company_id: Uuid, occurred_at: &str, action: &str) {
        sqlx::query(
            "INSERT INTO audit.change_records
               (id, company_id, actor_kind, action, entity, entity_id, personal_fields, subject_ids,
                occurred_at)
             VALUES ($1, $2, 'system', $3, 'partner', $4, '{}', '{}', $5::timestamptz)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(action)
        .bind(Uuid::now_v7())
        .bind(occurred_at)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn hands_one_month_of_the_company_per_page_and_says_when_there_are_more(pool: PgPool) {
        audit::migrate(&pool).await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE audit.change_records_2026_08 PARTITION OF audit.change_records
               FOR VALUES FROM ('2026-08-01 00:00:00+00') TO ('2026-09-01 00:00:00+00');
             CREATE TABLE audit.change_records_2026_10 PARTITION OF audit.change_records
               FOR VALUES FROM ('2026-10-01 00:00:00+00') TO ('2026-11-01 00:00:00+00');",
        )
        .execute(&pool)
        .await
        .unwrap();
        let company_id = Uuid::now_v7();
        change_record(
            &pool,
            company_id,
            "2026-08-15T12:00:00Z",
            "party.partner.register",
        )
        .await;
        change_record(
            &pool,
            company_id,
            "2026-10-02T12:00:00Z",
            "party.partner.update",
        )
        .await;
        change_record(
            &pool,
            Uuid::now_v7(),
            "2026-10-02T12:00:00Z",
            "party.partner.remove",
        )
        .await;
        let source = AuditCompanyData::new(pool);

        assert_eq!(source.count_rows(company_id).await.unwrap(), 2);
        let first = source.files(company_id, FIRST_PAGE).await.unwrap();
        let gap = source.files(company_id, FIRST_PAGE + 1).await.unwrap();
        let last = source.files(company_id, FIRST_PAGE + 2).await.unwrap();
        let beyond = source.files(company_id, FIRST_PAGE + 3).await.unwrap();

        assert_eq!(paths_of(&first), ["auditoria/alteracoes-2026-08.csv"]);
        assert!(first.has_more);
        assert!(gap.entries.is_empty() && gap.has_more);
        assert_eq!(paths_of(&last), ["auditoria/alteracoes-2026-10.csv"]);
        assert!(!last.has_more);
        assert!(beyond.entries.is_empty() && !beyond.has_more);
        let august = text_of(&first, "auditoria/alteracoes-2026-08.csv");
        let october = text_of(&last, "auditoria/alteracoes-2026-10.csv");
        assert!(
            august.contains("party.partner.register") && !august.contains("party.partner.update")
        );
        assert!(october.contains("party.partner.update"));
        assert!(!october.contains("party.partner.remove"));
    }
}
