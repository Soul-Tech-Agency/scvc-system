use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const OPENAPI: &str = include_str!("../../openapi.json");

const DENIED_PREFIXES: &[&str] = &[
    "staff_",
    "finance_employee_payment_",
    "auth_",
    "audit_",
    "data_export_",
    "party_partner_payment_account_",
    "party_member_",
    "tasks_attachment_",
    "fiscal_invoice_download",
    "app_",
];

const DENIED_OPERATIONS: &[&str] = &[
    "party_company_list",
    "party_user_get",
    "fiscal_profile_get",
    "procurement_purchase_request_person_names",
];

const DENIED_PATH_PREFIXES: &[&str] = &[
    "/employees",
    "/time-punches",
    "/time-sheets",
    "/employee-payments",
];

// shortcut: copied from each module's COMPANY_KINDS (drying, weighing serve only grain merchants); update when a module's kinds change.
const GRAIN_MERCHANT_ONLY: &[&str] = &["drying", "weighing"];

pub fn is_denied(operation_id: &str, path: &str) -> bool {
    DENIED_PREFIXES
        .iter()
        .any(|prefix| operation_id.starts_with(prefix))
        || DENIED_OPERATIONS.contains(&operation_id)
        || DENIED_PATH_PREFIXES
            .iter()
            .any(|prefix| path.starts_with(prefix))
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub location: &'static str,
    pub required: bool,
    pub schema: Value,
    pub description: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Operation {
    pub id: String,
    pub path: String,
    pub module: String,
    pub summary: String,
    pub permission: Option<String>,
    pub params: Vec<Param>,
}

impl Operation {
    pub fn serves(&self, company_kind: &str) -> bool {
        company_kind == "grain_merchant" || !GRAIN_MERCHANT_ONLY.contains(&self.module.as_str())
    }

    pub fn describe(&self) -> Value {
        let params: Vec<Value> = self
            .params
            .iter()
            .map(|param| {
                json!({
                    "name": param.name,
                    "in": param.location,
                    "required": param.required,
                    "schema": param.schema,
                    "description": param.description,
                })
            })
            .collect();
        json!({
            "operation_id": self.id,
            "module": self.module,
            "summary": self.summary,
            "path": self.path,
            "parameters": params,
        })
    }

    pub fn build_request(
        &self,
        path_args: &Map<String, Value>,
        query_args: &Map<String, Value>,
    ) -> Result<(String, Vec<(String, String)>), String> {
        for (args, location) in [(path_args, "path"), (query_args, "query")] {
            if let Some(name) = args.keys().find(|name| {
                !self
                    .params
                    .iter()
                    .any(|param| param.location == location && &param.name == *name)
            }) {
                return Err(format!("Parâmetro desconhecido em {location}: {name}."));
            }
        }
        let mut path = self.path.clone();
        let mut query = Vec::new();
        for param in &self.params {
            let args = if param.location == "path" {
                path_args
            } else {
                query_args
            };
            let Some(value) = args.get(&param.name).filter(|value| !value.is_null()) else {
                if param.required {
                    return Err(format!("Falta o parâmetro {}.", param.name));
                }
                continue;
            };
            if param.location == "path" {
                let value = scalar(&param.schema, value)
                    .filter(|value| is_safe_segment(value))
                    .ok_or_else(|| invalid(&param.name))?;
                path = path.replace(&format!("{{{}}}", param.name), &value);
            } else if param.schema["type"] == "array" {
                let items = value.as_array().ok_or_else(|| invalid(&param.name))?;
                for item in items {
                    let item =
                        scalar(&param.schema["items"], item).ok_or_else(|| invalid(&param.name))?;
                    query.push((param.name.clone(), item));
                }
            } else {
                let value = scalar(&param.schema, value).ok_or_else(|| invalid(&param.name))?;
                query.push((param.name.clone(), value));
            }
        }
        Ok((path, query))
    }
}

fn invalid(name: &str) -> String {
    format!("Valor inválido para {name}.")
}

fn is_safe_segment(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
}

fn scalar(schema: &Value, value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => return None,
    };
    if let Some(options) = schema["enum"].as_array() {
        return options
            .iter()
            .any(|option| option == &json!(text))
            .then_some(text);
    }
    match schema["type"].as_str() {
        Some("integer") => {
            let number: i64 = text.parse().ok()?;
            let in_range = schema["minimum"].as_i64().is_none_or(|min| number >= min)
                && schema["maximum"].as_i64().is_none_or(|max| number <= max);
            in_range.then(|| number.to_string())
        }
        Some("boolean") => matches!(text.as_str(), "true" | "false").then_some(text),
        _ if schema["format"] == "uuid" => Uuid::parse_str(&text).ok().map(|id| id.to_string()),
        _ => Some(text),
    }
}

#[derive(Debug)]
pub struct Catalog {
    operations: BTreeMap<String, Operation>,
}

impl Catalog {
    pub fn embedded() -> Result<Self, serde_json::Error> {
        Ok(Self::from_openapi(&serde_json::from_str(OPENAPI)?))
    }

    pub fn from_openapi(doc: &Value) -> Self {
        let mut operations = BTreeMap::new();
        for (path, item) in doc["paths"].as_object().into_iter().flatten() {
            let operation = &item["get"];
            let Some(id) = operation["operationId"].as_str() else {
                continue;
            };
            let ok = &operation["responses"]["200"];
            let returns_json = ok["content"]
                .as_object()
                .is_some_and(|content| content.contains_key("application/json"));
            if !returns_json || is_denied(id, path) {
                continue;
            }
            let params = operation["parameters"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|param| {
                    let location = match param["in"].as_str()? {
                        "path" => "path",
                        "query" => "query",
                        _ => return None,
                    };
                    Some(Param {
                        name: param["name"].as_str()?.to_owned(),
                        location,
                        required: param["required"].as_bool().unwrap_or(false),
                        schema: resolve(doc, &param["schema"]),
                        description: param["description"].as_str().map(str::to_owned),
                    })
                })
                .collect();
            operations.insert(
                id.to_owned(),
                Operation {
                    id: id.to_owned(),
                    path: path.clone(),
                    module: operation["tags"][0].as_str().unwrap_or_default().to_owned(),
                    summary: ok["description"].as_str().unwrap_or_default().to_owned(),
                    permission: permission(&operation["responses"]["403"]["description"]),
                    params,
                },
            );
        }
        Self { operations }
    }

    pub fn get(&self, operation_id: &str) -> Option<&Operation> {
        self.operations.get(operation_id)
    }

    pub fn operations(&self) -> impl Iterator<Item = &Operation> {
        self.operations.values()
    }
}

fn resolve(doc: &Value, schema: &Value) -> Value {
    let resolved = match schema["$ref"]
        .as_str()
        .and_then(|r| r.strip_prefix("#/components/schemas/"))
    {
        Some(name) => doc["components"]["schemas"][name].clone(),
        None => schema.clone(),
    };
    match resolved.get("items") {
        Some(items) if items.get("$ref").is_some() => {
            let mut resolved = resolved.clone();
            resolved["items"] = resolve(doc, items);
            resolved
        }
        _ => resolved,
    }
}

fn permission(description: &Value) -> Option<String> {
    description
        .as_str()?
        .split('`')
        .skip(1)
        .step_by(2)
        .find(|part| part.contains(':') && !part.contains(' '))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        Catalog::embedded().unwrap()
    }

    fn openapi_gets() -> Vec<(String, String)> {
        let doc: Value = serde_json::from_str(OPENAPI).unwrap();
        doc["paths"]
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(path, item)| {
                Some((
                    path.clone(),
                    item["get"]["operationId"].as_str()?.to_owned(),
                ))
            })
            .collect()
    }

    #[test]
    fn the_deny_list_matches_the_api_classification_of_every_read() {
        let classified: BTreeMap<&str, &str> = include_str!("../../assistant-operations.txt")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| {
                let mut columns = line.split_whitespace();
                Some((columns.next()?, columns.next()?))
            })
            .collect();
        let catalog = catalog();
        for (path, id) in openapi_gets() {
            let closed = match classified.get(id.as_str()) {
                Some(&"read") => false,
                Some(_) => true,
                None => panic!("{id} is not classified in assistant-operations.txt"),
            };
            if id == "party_user_get" {
                assert!(is_denied(&id, &path), "whoami reads {id}, it is not a tool");
                continue;
            }
            assert_eq!(is_denied(&id, &path), closed, "{id} {path}");
            assert_eq!(catalog.get(&id).is_none(), closed, "{id} {path}");
        }
    }

    #[test]
    fn no_staff_operation_is_reachable() {
        let catalog = catalog();
        let staff: Vec<_> = openapi_gets()
            .into_iter()
            .filter(|(_, id)| id.starts_with("staff_"))
            .collect();
        assert!(staff.len() >= 5, "openapi.json should list staff reads");
        for (_, id) in staff {
            assert!(catalog.get(&id).is_none(), "{id} is reachable");
        }
    }

    #[test]
    fn no_employee_payment_is_reachable() {
        let catalog = catalog();
        let payments: Vec<_> = openapi_gets()
            .into_iter()
            .filter(|(path, _)| path.starts_with("/employee-payments"))
            .collect();
        assert!(!payments.is_empty());
        for (_, id) in payments {
            assert!(catalog.get(&id).is_none(), "{id} is reachable");
        }
    }

    #[test]
    fn no_reachable_path_holds_employees() {
        for operation in catalog().operations() {
            assert!(
                !DENIED_PATH_PREFIXES
                    .iter()
                    .any(|prefix| operation.path.starts_with(prefix)),
                "{} is reachable",
                operation.id
            );
            assert!(!operation.module.is_empty() && operation.module != "staff");
        }
    }

    #[test]
    fn files_secrets_sessions_audit_and_payment_accounts_are_out() {
        let catalog = catalog();
        for id in [
            "auth_session_list",
            "auth_integration_key_list",
            "audit_request_record_list",
            "audit_change_record_get",
            "data_export_company_export_download",
            "party_partner_payment_account_list",
            "party_member_list",
            "fiscal_invoice_download_pdf",
            "fiscal_invoice_download",
            "tasks_attachment_file",
            "fiscal_profile_get",
            "party_company_list",
        ] {
            assert!(catalog.get(id).is_none(), "{id} is reachable");
        }
    }

    #[test]
    fn business_reads_are_offered_with_their_permission() {
        let catalog = catalog();
        let partners = catalog.get("party_partner_list").unwrap();
        assert_eq!(partners.permission.as_deref(), Some("partner:read"));
        assert_eq!(partners.path, "/partners");
        assert!(catalog.get("finance_title_list").is_some());
        assert!(catalog.get("inventory_stock_balance_list").is_some());
    }

    #[test]
    fn grain_merchant_modules_are_hidden_from_farms() {
        let catalog = catalog();
        let tickets = catalog.get("weighing_ticket_list").unwrap();
        assert!(!tickets.serves("farm"));
        assert!(tickets.serves("grain_merchant"));
        assert!(catalog.get("party_partner_list").unwrap().serves("farm"));
    }

    #[test]
    fn builds_the_path_and_query() {
        let catalog = catalog();
        let id = Uuid::now_v7();
        let get = catalog.get("party_partner_get").unwrap();
        let (path, query) = get
            .build_request(
                json!({ "id": id.to_string() }).as_object().unwrap(),
                &Map::new(),
            )
            .unwrap();
        assert_eq!(path, format!("/partners/{id}"));
        assert!(query.is_empty());

        let list = catalog.get("party_partner_list").unwrap();
        let (_, query) = list
            .build_request(
                &Map::new(),
                json!({ "per_page": 50, "type": "producer" })
                    .as_object()
                    .unwrap(),
            )
            .unwrap();
        assert!(query.contains(&("per_page".to_owned(), "50".to_owned())));
        assert!(query.contains(&("type".to_owned(), "producer".to_owned())));
    }

    #[test]
    fn rejects_invalid_parameters() {
        let catalog = catalog();
        let list = catalog.get("party_partner_list").unwrap();
        let query = |value: Value| list.build_request(&Map::new(), value.as_object().unwrap());
        assert!(query(json!({ "per_page": 101 })).is_err());
        assert!(query(json!({ "type": "alien" })).is_err());
        assert!(query(json!({ "unknown": 1 })).is_err());
        let get = catalog.get("party_partner_get").unwrap();
        assert!(get.build_request(&Map::new(), &Map::new()).is_err());
        assert!(
            get.build_request(
                json!({ "id": "../members" }).as_object().unwrap(),
                &Map::new()
            )
            .is_err()
        );
    }

    #[test]
    fn repeats_array_query_values() {
        let catalog = catalog();
        let tasks = catalog.get("tasks_task_list").unwrap();
        let status = tasks.params.iter().find(|p| p.name == "status").unwrap();
        let first = status.schema["items"]["enum"][0]
            .as_str()
            .unwrap()
            .to_owned();
        let (_, query) = tasks
            .build_request(
                &Map::new(),
                json!({ "status": [first] }).as_object().unwrap(),
            )
            .unwrap();
        assert_eq!(query, vec![("status".to_owned(), first)]);
    }

    #[test]
    fn reads_keyed_by_a_partner_are_offered_for_the_employee_check() {
        let catalog = catalog();
        for (id, param) in [
            ("fiscal_partner_tax_profile_get", "partner_id"),
            ("finance_producer_withholding_get", "producer_id"),
            ("finance_title_list", "partner_id"),
        ] {
            let operation = catalog.get(id).unwrap();
            assert!(operation.params.iter().any(|p| p.name == param), "{id}");
        }
    }
}
