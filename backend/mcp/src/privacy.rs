use std::collections::HashSet;

use serde_json::{Map, Value};
use uuid::Uuid;

pub const UNAVAILABLE: &str = "Este registro não está disponível para o assistente.";

#[derive(Debug, Default)]
pub struct Employees {
    ids: HashSet<String>,
    names: HashSet<String>,
    documents: HashSet<String>,
}

fn normalized(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl Employees {
    pub fn add(&mut self, partners: &[Value]) {
        for partner in partners.iter().filter(|partner| is_employee(partner)) {
            if let Some(id) = partner["id"].as_str() {
                self.ids.insert(id.to_owned());
            }
            if let Some(name) = partner["name"].as_str() {
                self.names.insert(normalized(name));
            }
            if let Some(document) = partner["document"].as_str() {
                self.documents.insert(document.to_owned());
            }
        }
    }

    pub fn mentioned_in(&self, args: &Map<String, Value>) -> bool {
        args.values().any(|value| match value {
            Value::String(text) => self.ids.contains(text),
            Value::Array(items) => items
                .iter()
                .any(|item| item.as_str().is_some_and(|text| self.ids.contains(text))),
            _ => false,
        })
    }

    fn is_one(&self, value: &Value) -> bool {
        value["id"].as_str().is_some_and(|id| self.ids.contains(id))
    }

    fn hides(&self, key: &str, value: &Value) -> bool {
        let Some(text) = value.as_str() else {
            return self.is_one(value);
        };
        self.ids.contains(text)
            || (key.ends_with("name") && self.names.contains(&normalized(text)))
            || ((key == "document" || key.ends_with("_document")) && self.documents.contains(text))
    }

    fn redact(&self, value: &mut Value) {
        match value {
            Value::Object(fields) => {
                let hidden: Vec<String> = fields
                    .iter()
                    .filter(|(key, value)| self.hides(key, value))
                    .map(|(key, _)| key.clone())
                    .collect();
                for key in hidden {
                    fields.remove(&key);
                    if let Some(prefix) = key.strip_suffix("_id") {
                        let prefix = format!("{prefix}_");
                        fields.retain(|key, _| !key.starts_with(&prefix));
                    }
                }
                fields.values_mut().for_each(|value| self.redact(value));
            }
            Value::Array(items) => {
                items.retain(|item| !self.is_one(item));
                items.iter_mut().for_each(|item| self.redact(item));
            }
            _ => {}
        }
    }
}

pub fn apply(
    operation_id: &str,
    body: &mut Value,
    employees: &Employees,
) -> Result<(), &'static str> {
    if employees.is_one(&body["data"]) {
        return Err(UNAVAILABLE);
    }
    employees.redact(body);
    match operation_id {
        "party_partner_list" => {
            if let Some(items) = body["data"].as_array_mut() {
                items.retain(|partner| !is_employee(partner));
            }
        }
        "party_partner_get" if is_employee(&body["data"]) => return Err(UNAVAILABLE),
        _ => {}
    }
    if let Some(items) = body.get_mut("data").and_then(Value::as_array_mut) {
        items.iter_mut().for_each(drop_personal);
    }
    if holds_secret(body) {
        return Err("A resposta foi bloqueada por conter um dado sigiloso.");
    }
    Ok(())
}

fn is_employee(partner: &Value) -> bool {
    partner["types"]
        .as_array()
        .is_some_and(|types| types.iter().any(|kind| kind == "employee"))
}

fn is_personal(key: &str) -> bool {
    ["document", "phone", "email", "address"]
        .iter()
        .any(|name| key == *name || key.ends_with(&format!("_{name}")))
        || matches!(key, "street" | "zip" | "state_registration")
}

fn drop_personal(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|key, _| !is_personal(key));
            fields.values_mut().for_each(drop_personal);
        }
        Value::Array(items) => items.iter_mut().for_each(drop_personal),
        _ => {}
    }
}

fn holds_secret(value: &Value) -> bool {
    match value {
        Value::String(text) => looks_like_secret(text),
        Value::Object(fields) => fields.values().any(holds_secret),
        Value::Array(items) => items.iter().any(holds_secret),
        _ => false,
    }
}

fn looks_like_secret(text: &str) -> bool {
    ["sca_", "scr_", "scc_"]
        .iter()
        .any(|prefix| text.starts_with(prefix))
        || text
            .split_once('.')
            .is_some_and(|(id, secret)| secret.len() >= 16 && Uuid::parse_str(id).is_ok())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn drops_employees_from_partner_lists() {
        let mut body = json!({ "data": [
            { "name": "Produtor", "types": ["producer"] },
            { "name": "Funcionário", "types": ["employee"] },
            { "name": "Ambos", "types": ["producer", "employee"] },
        ], "meta": { "page": 1 } });
        apply("party_partner_list", &mut body, &Employees::default()).unwrap();
        assert_eq!(
            body["data"],
            json!([{ "name": "Produtor", "types": ["producer"] }])
        );
    }

    #[test]
    fn refuses_an_employee_partner_details() {
        let mut body = json!({ "data": { "name": "Funcionário", "types": ["employee"] } });
        assert_eq!(
            apply("party_partner_get", &mut body, &Employees::default()),
            Err(UNAVAILABLE)
        );
    }

    #[test]
    fn lists_drop_documents_phones_emails_and_addresses() {
        let mut body = json!({ "data": [{
            "name": "Produtor",
            "document": "52998224725",
            "phone": "+5514988887777",
            "email": "a@b.com",
            "address": { "street": "Rua" },
            "state_registration": "123",
            "partner_document": "52998224725",
            "user_phone": "+5514988887777",
            "nested": { "issuer_document": "11222333000181", "kept": 1 },
            "document_kind": "cpf",
        }], "meta": {} });
        apply("finance_title_list", &mut body, &Employees::default()).unwrap();
        assert_eq!(
            body["data"],
            json!([{ "name": "Produtor", "nested": { "kept": 1 }, "document_kind": "cpf" }])
        );
    }

    #[test]
    fn one_record_keeps_what_the_screen_shows() {
        let mut body = json!({ "data": { "name": "Produtor", "document": "52998224725", "types": ["producer"] } });
        apply("party_partner_get", &mut body, &Employees::default()).unwrap();
        assert_eq!(body["data"]["document"], "52998224725");
    }

    #[test]
    fn blocks_token_shaped_values() {
        for secret in [
            "sca_abc",
            "scr_abc",
            "0190a8a8-7b1c-7c3e-8f00-000000000000.abcdefghijklmnopqrstuvwxyz",
        ] {
            let mut body = json!({ "data": { "note": secret } });
            assert!(
                apply("tasks_task_get", &mut body, &Employees::default()).is_err(),
                "{secret}"
            );
        }
        let mut body = json!({ "data": { "note": "Ok. Tudo certo." } });
        assert!(apply("tasks_task_get", &mut body, &Employees::default()).is_ok());
    }

    fn employees() -> Employees {
        let mut employees = Employees::default();
        employees.add(&[
            json!({ "id": "e1", "name": "José  da Silva", "document": "11144477735", "types": ["employee"] }),
            json!({ "id": "p1", "name": "Produtor", "document": "52998224725", "types": ["producer"] }),
        ]);
        employees
    }

    #[test]
    fn titles_of_an_employee_keep_the_amounts_without_the_partner() {
        let mut body = json!({ "data": [
            { "id": "t1", "amount": "100.00", "partner_id": "e1", "partner_name": "José da Silva", "category_name": "Salário" },
            { "id": "t2", "amount": "50.00", "partner_id": "p1", "partner_name": "Produtor" },
        ] });
        apply("finance_title_list", &mut body, &employees()).unwrap();
        assert_eq!(
            body["data"][0],
            json!({ "id": "t1", "amount": "100.00", "category_name": "Salário" })
        );
        assert_eq!(body["data"][1]["partner_name"], "Produtor");
    }

    #[test]
    fn hides_employee_names_ids_and_documents_anywhere() {
        let mut body = json!({ "data": {
            "contract_partner_name": "JOSÉ DA SILVA",
            "recipient_document": "11144477735",
            "choices": { "producer": "e1", "carrier": "p1" },
            "participants": [{ "partner_id": "e1", "partner_name": "x", "partner_type": "employee", "name": "José da Silva", "own_stock": false }],
            "people": [{ "id": "e1", "name": "José da Silva" }, { "id": "p1", "name": "Produtor" }],
        } });
        apply("weighing_ticket_get", &mut body, &employees()).unwrap();
        assert_eq!(
            body["data"],
            json!({
                "choices": { "carrier": "p1" },
                "participants": [{ "own_stock": false }],
                "people": [{ "id": "p1", "name": "Produtor" }],
            })
        );
    }

    #[test]
    fn refuses_a_record_that_is_an_employee() {
        let mut body =
            json!({ "data": { "id": "e1", "name": "José da Silva", "types": ["producer"] } });
        assert_eq!(
            apply("party_partner_get", &mut body, &employees()),
            Err(UNAVAILABLE)
        );
    }

    #[test]
    fn finds_an_employee_in_the_arguments() {
        let employees = employees();
        assert!(employees.mentioned_in(json!({ "id": "e1" }).as_object().unwrap()));
        assert!(employees.mentioned_in(json!({ "ids": ["p1", "e1"] }).as_object().unwrap()));
        assert!(!employees.mentioned_in(json!({ "id": "p1" }).as_object().unwrap()));
    }
}
