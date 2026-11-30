use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct MonitoringCompanyData {
    pool: PgPool,
}

impl MonitoringCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for MonitoringCompanyData {
    fn folder(&self) -> &'static str {
        "cameras"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        Ok(ExportBatch::last(
            monitoring::export_company(&self.pool, company_id).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    async fn camera_of(pool: &PgPool, company_id: Uuid, name: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO monitoring.cameras
               (id, company_id, name, publish_secret_hash, secret_rotated_at, created_at)
             VALUES ($1, $2, $3, $4, now(), now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(name)
        .bind("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn hands_only_the_cameras_of_the_company_asked_for_in_its_folder(pool: PgPool) {
        monitoring::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let own = camera_of(&pool, company_id, "Portaria").await;
        let foreign = camera_of(&pool, Uuid::now_v7(), "Balança Alheia").await;
        let source = MonitoringCompanyData::new(pool);

        let first = source.files(company_id, FIRST_PAGE).await.unwrap();
        let second = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        assert_eq!(source.folder(), "cameras");
        assert!(!first.has_more);
        assert_eq!(paths_of(&first), ["cameras/cameras.csv"]);
        let cameras = text_of(&first, "cameras/cameras.csv");
        assert!(cameras.contains(&own.to_string()) && cameras.contains("Portaria"));
        assert!(!cameras.contains(&foreign.to_string()) && !cameras.contains("Balança Alheia"));
        assert!(!cameras.contains("ba7816bf"));
        assert!(second.entries.is_empty() && !second.has_more);
    }

    #[sqlx::test]
    async fn a_company_without_cameras_hands_no_file(pool: PgPool) {
        monitoring::migrate(&pool).await.unwrap();
        let source = MonitoringCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert!(batch.entries.is_empty() && !batch.has_more);
    }
}
