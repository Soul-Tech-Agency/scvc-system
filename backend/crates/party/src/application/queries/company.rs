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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyLinkSummary {
    pub link_id: Uuid,
    pub grain_merchant_company_id: Uuid,
    pub grain_merchant_name: String,
    pub partner_id: Uuid,
    pub partner_removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyLogo {
    pub file_key: String,
    pub media_type: String,
    pub width_px: u32,
    pub height_px: u32,
    pub sha256: [u8; 32],
}
