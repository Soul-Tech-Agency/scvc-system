use shared_kernel::RepositoryError;
use shared_kernel::value_objects::{CompanyKind, Document};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{corrupt, repository_error};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanySummary {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub kind: CompanyKind,
}

#[derive(FromRow)]
struct CompanySummaryRow {
    id: Uuid,
    name: String,
    document: String,
    kind: String,
}

const FIND_COMPANIES: &str = "
SELECT id, name, document, kind
FROM party.companies
WHERE id = ANY($1) AND deleted_at IS NULL";

pub async fn find_companies(
    pool: &PgPool,
    ids: &[Uuid],
) -> Result<Vec<CompanySummary>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, CompanySummaryRow>(FIND_COMPANIES)
        .bind(ids)
        .fetch_all(pool)
        .await
        .map_err(repository_error)?;
    rows.into_iter()
        .map(|row| {
            Ok(CompanySummary {
                id: row.id,
                name: row.name,
                document: Document::new(&row.document).map_err(corrupt)?,
                kind: row.kind.parse().map_err(corrupt)?,
            })
        })
        .collect()
}
