use shared_kernel::value_objects::{Address, Document, PartnerType, Phone};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerSummary {
    pub id: Uuid,
    pub name: String,
    pub types: Vec<PartnerType>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeePartner {
    pub id: Uuid,
    pub name: String,
    pub document: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerDocument {
    pub id: Uuid,
    pub name: String,
    pub document: Option<Document>,
}

/// One of the fiscal documents a partner has or had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiscalDocument {
    pub id: Uuid,
    pub partner_id: Uuid,
    pub unit_name: Option<String>,
    pub document: Document,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerDetails {
    pub id: Uuid,
    pub name: String,
    pub document: Option<Document>,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerPrint {
    pub id: Uuid,
    pub name: String,
    pub document: Option<Document>,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
    pub phone: Option<Phone>,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerRef {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub removed: bool,
}
