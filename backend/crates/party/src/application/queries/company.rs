use shared_kernel::value_objects::{CompanyKind, Document};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanySummary {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub kind: CompanyKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantCompany {
    pub company_id: Uuid,
    pub name: String,
    pub owner: bool,
    pub assistant_enabled: bool,
}
