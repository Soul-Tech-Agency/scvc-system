use shared_kernel::RepositoryError;
use shared_kernel::value_objects::{Address, Document, PartnerType};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerSummary {
    pub id: Uuid,
    pub name: String,
    pub types: Vec<PartnerType>,
}

pub async fn find_partners(
    _pool: &PgPool,
    _company_id: Uuid,
    _ids: &[Uuid],
) -> Result<Vec<PartnerSummary>, RepositoryError> {
    todo!()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerDetails {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
}

pub async fn find_partner_details(
    _pool: &PgPool,
    _company_id: Uuid,
    _ids: &[Uuid],
) -> Result<Vec<PartnerDetails>, RepositoryError> {
    todo!()
}
