use shared_kernel::RepositoryError;
use shared_kernel::value_objects::{CompanyKind, Document};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanySummary {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub kind: CompanyKind,
}

pub async fn find_companies(
    _pool: &PgPool,
    _ids: &[Uuid],
) -> Result<Vec<CompanySummary>, RepositoryError> {
    todo!()
}
