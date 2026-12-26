use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::check_repository::{
    CheckRepository, IssuedKey, Listed, StoredIssued, StoredVersion, VersionKey,
};

pub struct PgCheckRepository {
    pool: PgPool,
}

impl PgCheckRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct IssuedRow {
    layout_revision: i32,
    definition: Value,
    field_values: Value,
    number: i64,
    issued_at: DateTime<Utc>,
    file_id: Uuid,
    logo_sha256: Option<Vec<u8>>,
}

#[async_trait]
impl CheckRepository for PgCheckRepository {
    async fn list(&self, until: DateTime<Utc>) -> Result<Listed, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let versions: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
            "SELECT company_id, template_id, number FROM printable_forms.template_versions
             WHERE status = 'published' AND published_at <= $1
             ORDER BY template_id, number",
        )
        .bind(until)
        .fetch_all(&mut *tx)
        .await?;
        let issued: Vec<(Uuid, Uuid, Vec<u8>)> = sqlx::query_as(
            "SELECT company_id, id, file_sha256 FROM printable_forms.issued_forms
             WHERE issued_at <= $1
             ORDER BY id",
        )
        .bind(until)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Listed {
            versions: versions
                .into_iter()
                .map(|(company_id, template_id, number)| VersionKey {
                    company_id,
                    template_id,
                    number,
                })
                .collect(),
            issued: issued
                .into_iter()
                .map(|(company_id, id, file_sha256)| IssuedKey {
                    company_id,
                    id,
                    file_sha256,
                })
                .collect(),
        })
    }

    async fn version(&self, key: VersionKey) -> Result<Option<StoredVersion>, RepositoryError> {
        let row: Option<(i32, Value)> = sqlx::query_as(
            "SELECT layout_revision, definition FROM printable_forms.template_versions
             WHERE company_id = $1 AND template_id = $2 AND number = $3 AND status = 'published'",
        )
        .bind(key.company_id)
        .bind(key.template_id)
        .bind(key.number)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(layout_revision, definition)| StoredVersion {
            layout_revision,
            definition,
        }))
    }

    async fn issued(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<StoredIssued>, RepositoryError> {
        let row: Option<IssuedRow> = sqlx::query_as(
            "SELECT v.layout_revision, v.definition, i.field_values, i.number, i.issued_at,
                    i.file_id, i.logo_sha256
             FROM printable_forms.issued_forms i
             JOIN printable_forms.template_versions v
               ON v.company_id = i.company_id AND v.template_id = i.template_id
              AND v.number = i.template_version
             WHERE i.company_id = $1 AND i.id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| StoredIssued {
            version: StoredVersion {
                layout_revision: row.layout_revision,
                definition: row.definition,
            },
            field_values: row.field_values,
            number: row.number,
            issued_at: row.issued_at,
            file_id: row.file_id,
            logo_sha256: row.logo_sha256,
        }))
    }
}
