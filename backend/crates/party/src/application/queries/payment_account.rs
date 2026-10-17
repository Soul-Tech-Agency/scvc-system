use shared_kernel::value_objects::Document;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentAccountSummary {
    pub partner_id: Uuid,
    pub account_id: Uuid,
    pub method: String,
    pub pix_key_type: Option<String>,
    pub pix_key: Option<String>,
    pub bank_code: Option<String>,
    pub branch: Option<String>,
    pub number: Option<String>,
    pub account_kind: Option<String>,
    pub holder_name: Option<String>,
    pub holder_document: Option<Document>,
    pub notes: Option<String>,
}
