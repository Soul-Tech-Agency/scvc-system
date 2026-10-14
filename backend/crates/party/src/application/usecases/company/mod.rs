pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;

use crate::enterprise::entities::company::Company;

const PERSONAL_FIELDS: [&str; 1] = ["/document"];

fn company_json(company: &Company) -> serde_json::Value {
    json!({
        "id": company.id(),
        "name": company.name(),
        "document": company.document().as_str(),
        "kind": company.kind().as_str(),
        "created_at": company.created_at(),
        "deleted_at": company.deleted_at(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::company_owned_by;

    #[test]
    fn every_personal_field_points_to_a_value_of_the_audited_company() {
        let json = company_json(&company_owned_by(uuid::Uuid::now_v7()));

        for pointer in PERSONAL_FIELDS {
            assert!(
                json.pointer(pointer).is_some_and(|value| value.is_string()),
                "{pointer}"
            );
        }
    }

    #[test]
    fn the_audited_company_keeps_its_kind_as_stored() {
        let json = company_json(&company_owned_by(uuid::Uuid::now_v7()));

        assert_eq!(json["kind"], "grain_merchant");
        assert_eq!(json["document"], "11222333000181");
        assert!(json["deleted_at"].is_null());
    }
}
