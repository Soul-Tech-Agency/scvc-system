use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::company_logo_repository::CompanyLogoRepository;
use crate::enterprise::entities::company_logo::{CompanyLogo, CompanyLogoRecord};
use crate::enterprise::value_objects::logo_media_type::LogoMediaType;

#[derive(sqlx::FromRow)]
struct LogoRow {
    company_id: Uuid,
    media_type: String,
    width_px: i32,
    height_px: i32,
    updated_at: DateTime<Utc>,
}

fn pixels(value: i32) -> Result<u32, RepositoryError> {
    u32::try_from(value).map_err(|error| RepositoryError::Unexpected(Box::new(error)))
}

impl LogoRow {
    fn into_logo(self) -> Result<CompanyLogo, RepositoryError> {
        CompanyLogo::restore(CompanyLogoRecord {
            company_id: self.company_id,
            media_type: self.media_type.parse::<LogoMediaType>().map_err(corrupt)?,
            width_px: pixels(self.width_px)?,
            height_px: pixels(self.height_px)?,
            updated_at: self.updated_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgCompanyLogoRepository {
    pool: PgPool,
}

impl PgCompanyLogoRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyLogoRepository for PgCompanyLogoRepository {
    async fn find_many(&self, company_ids: &[Uuid]) -> Result<Vec<CompanyLogo>, RepositoryError> {
        sqlx::query_as::<_, LogoRow>(
            "SELECT company_id, media_type, width_px, height_px, updated_at
             FROM party.company_logos
             WHERE company_id = ANY($1)
             ORDER BY company_id",
        )
        .bind(company_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(LogoRow::into_logo)
        .collect()
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use sqlx::PgPool;
    use uuid::Uuid;

    pub const SHA256: [u8; 32] = [7; 32];

    pub async fn insert_logo(
        pool: &PgPool,
        company_id: Uuid,
        media_type: &str,
        size_bytes: i32,
    ) -> Uuid {
        let file_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.company_logos
               (company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
                updated_by, updated_at)
             VALUES ($1, $2, $3, 600, 200, $4, $5, $6, '2026-12-01T12:00:00Z')",
        )
        .bind(company_id)
        .bind(file_id)
        .bind(media_type)
        .bind(size_bytes)
        .bind(SHA256.as_slice())
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        file_id
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::testing::insert_logo;
    use super::*;
    use crate::infra::database::testing::migrate;

    async fn company(pool: &PgPool, document: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES ($1, 'Fazenda', $2, 'farm', 1, now())",
        )
        .bind(id)
        .bind(document)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_logos_of_the_asked_companies_only(pool: PgPool) {
        migrate(&pool).await;
        let with_logo = company(&pool, "11222333000181").await;
        let other = company(&pool, "11444777000161").await;
        let without_logo = company(&pool, "34028316000103").await;
        insert_logo(&pool, with_logo, "image/png", 1000).await;
        insert_logo(&pool, other, "image/jpeg", 1000).await;

        let logos = PgCompanyLogoRepository::new(pool)
            .find_many(&[with_logo, without_logo])
            .await
            .unwrap();

        assert_eq!(logos.len(), 1);
        let logo = &logos[0];
        assert_eq!(logo.company_id(), with_logo);
        assert_eq!(logo.media_type(), LogoMediaType::Png);
        assert_eq!((logo.width_px(), logo.height_px()), (600, 200));
        assert_eq!(
            logo.updated_at(),
            "2026-12-01T12:00:00Z".parse::<DateTime<Utc>>().unwrap()
        );
    }
}
