pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod purge;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod update;

use serde_json::{Value, json};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Address, AddressFields};

use crate::enterprise::entities::Partner;

pub(crate) const PERSONAL_FIELDS: [&str; 3] = ["/name", "/phone", "/document"];

const DOCUMENT_IN_USE: &str = "Já existe um parceiro com este CPF ou CNPJ.";

fn document_in_use() -> DomainError {
    DomainError::rule("document_in_use", DOCUMENT_IN_USE)
}

fn address(fields: Option<AddressFields>) -> Result<Option<Address>, DomainError> {
    fields.map(Address::new).transpose()
}

pub(crate) fn snapshot(partner: &Partner) -> Value {
    json!({
        "id": partner.id(),
        "name": partner.name(),
        "phone": partner.phone().as_str(),
        "document": partner.document().as_str(),
        "types": partner.types().iter().map(|t| t.as_str()).collect::<Vec<_>>(),
        "state_registration": partner.state_registration(),
        "address": partner.address().map(|a| json!({
            "street": a.street(),
            "number": a.number(),
            "complement": a.complement(),
            "district": a.district(),
            "city": a.city(),
            "city_code": a.city_code(),
            "state": a.state(),
            "zip": a.zip(),
        })),
        "created_at": partner.created_at(),
        "deleted_at": partner.deleted_at(),
    })
}
