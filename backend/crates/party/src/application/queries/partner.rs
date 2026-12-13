use shared_kernel::value_objects::{Address, Document, PartnerType};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerDetails {
    pub id: Uuid,
    pub name: String,
    pub document: Option<Document>,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerRef {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerName {
    pub id: Uuid,
    pub name: String,
}
