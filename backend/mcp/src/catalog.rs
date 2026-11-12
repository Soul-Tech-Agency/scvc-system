use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::operations::{Class, Delete, Entry, Operations};

pub const OPENAPI: &str = include_str!("../../openapi.json");

const WHOAMI_ONLY: &str = "party_user_get";

// shortcut: copied from each module's COMPANY_KINDS (drying, weighing serve only grain merchants); update when a module's kinds change.
const GRAIN_MERCHANT_ONLY: &[&str] = &["drying", "weighing"];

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
    pub method: String,
    pub class: Class,
    pub delete: Delete,
    pub label: String,
    pub body: Option<Value>,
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

    pub fn is_write(&self) -> bool {
        self.class.is_write()
    }

    pub fn describe_full(&self) -> Value {
        let mut described = self.describe();
        described["label"] = json!(self.label);
        described["method"] = json!(self.method.to_uppercase());
        described["kind"] = json!(if self.is_write() { "write" } else { "read" });
        if let Some(body) = &self.body {
            described["body"] = body.clone();
        }
        described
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
    classes: Operations,
}

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

impl Catalog {
    pub fn embedded() -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self::from_openapi(
            &serde_json::from_str(OPENAPI)?,
            Operations::embedded()?,
        ))
    }

    pub fn from_openapi(doc: &Value, classes: Operations) -> Self {
        let mut operations = BTreeMap::new();
        for (path, item) in doc["paths"].as_object().into_iter().flatten() {
            for method in METHODS {
                let operation = &item[method];
                let Some(id) = operation["operationId"].as_str() else {
                    continue;
                };
                if id == WHOAMI_ONLY {
                    continue;
                }
                let Some(Entry {
                    class,
                    delete,
                    label,
                }) = classes.get(id).cloned()
                else {
                    continue;
                };
                let ok = &operation["responses"]["200"];
                let returns_json = ok["content"]
                    .as_object()
                    .is_some_and(|content| content.contains_key("application/json"));
                let wanted = if method == "get" {
                    class.is_read() && returns_json
                } else {
                    class.is_write()
                };
                if !wanted {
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
                let body = operation["requestBody"]["content"]["application/json"]
                    .get("schema")
                    .map(|schema| inline(doc, schema, 0));
                operations.insert(
                    id.to_owned(),
                    Operation {
                        id: id.to_owned(),
                        path: path.clone(),
                        module: operation["tags"][0].as_str().unwrap_or_default().to_owned(),
                        summary: ok["description"].as_str().unwrap_or_default().to_owned(),
                        permission: permission(&operation["responses"]["403"]["description"]),
                        params,
                        method: method.to_owned(),
                        class,
                        delete,
                        label,
                        body,
                    },
                );
            }
        }
        Self {
            operations,
            classes,
        }
    }

    pub fn class_of(&self, operation_id: &str) -> Option<Class> {
        self.classes.get(operation_id).map(|entry| entry.class)
    }

    pub fn reachable<'a>(&'a self, scope: &str) -> impl Iterator<Item = &'a Operation> + use<'a> {
        let scope = scope.to_owned();
        self.operations
            .values()
            .filter(move |operation| operation.class.reached_by(&scope))
    }

    pub fn write_route(&self, method: &str, path: &str, scope: &str) -> bool {
        if path.contains('#') {
            return false;
        }
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let keys: Vec<String> = reqwest::Url::parse(&format!("http://localhost/?{query}"))
            .map(|url| url.query_pairs().map(|(key, _)| key.into_owned()).collect())
            .unwrap_or_default();
        let segments: Vec<&str> = path.split('/').collect();
        self.reachable(scope)
            .filter(|operation| operation.is_write())
            .filter(|operation| operation.method.eq_ignore_ascii_case(method))
            .filter(|operation| {
                operation.class != Class::WriteS || crate::enrichers::has(&operation.id)
            })
            .filter(|operation| {
                keys.iter().all(|key| {
                    operation
                        .params
                        .iter()
                        .any(|param| param.location == "query" && &param.name == key)
                })
            })
            .any(|operation| {
                let template: Vec<&str> = operation.path.split('/').collect();
                template.len() == segments.len()
                    && template.iter().zip(&segments).all(|(part, segment)| {
                        match part
                            .strip_prefix('{')
                            .and_then(|part| part.strip_suffix('}'))
                        {
                            Some(name) => operation
                                .params
                                .iter()
                                .find(|param| param.location == "path" && param.name == name)
                                .is_some_and(|param| {
                                    scalar(&param.schema, &json!(segment))
                                        .is_some_and(|value| is_safe_segment(&value))
                                }),
                            None => part == segment,
                        }
                    })
            })
    }

    pub fn read_at(&self, path: &str, scope: &str) -> Option<&Operation> {
        self.reachable(scope)
            .find(|operation| operation.method == "get" && operation.path == path)
    }

    pub fn get(&self, operation_id: &str) -> Option<&Operation> {
        self.operations.get(operation_id)
    }

    pub fn operations(&self) -> impl Iterator<Item = &Operation> {
        self.operations.values()
    }
}

pub const MAX_REF_DEPTH: usize = 8;

/// Replaces every `$ref` with the schema it names. Depth counts only the
/// references followed, at most `MAX_REF_DEPTH`; a reference already being
/// expanded on the current path (a recursive schema) becomes `{}`.
pub fn inline(doc: &Value, schema: &Value, depth: usize) -> Value {
    expand(doc, schema, depth, &mut Vec::new())
}

fn expand<'a>(doc: &'a Value, schema: &'a Value, depth: usize, path: &mut Vec<&'a str>) -> Value {
    match schema {
        Value::Object(fields) => {
            if let Some(name) = fields
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|r| r.strip_prefix("#/components/schemas/"))
            {
                if depth >= MAX_REF_DEPTH || path.contains(&name) {
                    return json!({});
                }
                path.push(name);
                let expanded = expand(doc, &doc["components"]["schemas"][name], depth + 1, path);
                path.pop();
                return expanded;
            }
            Value::Object(
                fields
                    .iter()
                    .filter(|(key, _)| key.as_str() != "example")
                    .map(|(key, value)| (key.clone(), expand(doc, value, depth, path)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| expand(doc, item, depth, path))
                .collect(),
        ),
        other => other.clone(),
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

    fn ids<'a>(catalog: &'a Catalog, scope: &'a str) -> Vec<&'a str> {
        catalog
            .reachable(scope)
            .map(|operation| operation.id.as_str())
            .collect()
    }

    #[test]
    fn the_catalog_equals_the_file_for_each_scope() {
        let catalog = catalog();
        let classes = Operations::embedded().unwrap();
        for scope in ["read", "partners_titles", "full"] {
            let mut expected: Vec<&str> = classes
                .iter()
                .filter(|(id, _)| id.as_str() != WHOAMI_ONLY)
                .filter(|(id, _)| !crate::enrichers::PREVIEW_ONLY.contains(&id.as_str()))
                .filter(|(_, entry)| entry.class.reached_by(scope))
                .map(|(id, _)| id.as_str())
                .collect();
            let mut found = ids(&catalog, scope);
            expected.sort_unstable();
            found.sort_unstable();
            assert_eq!(found, expected, "{scope}");
        }
    }

    #[test]
    fn the_own_account_read_is_no_tool_but_whoami() {
        let catalog = catalog();
        assert_eq!(
            catalog.class_of(WHOAMI_ONLY),
            Some(Class::Read),
            "the API classifies it as a read"
        );
        assert!(catalog.get(WHOAMI_ONLY).is_none());
        for scope in ["read", "partners_titles", "full"] {
            assert!(!ids(&catalog, scope).contains(&WHOAMI_ONLY), "{scope}");
        }
    }

    #[test]
    fn purge_and_closed_operations_are_in_no_scope() {
        let catalog = catalog();
        let classes = Operations::embedded().unwrap();
        for (id, entry) in classes.iter() {
            if matches!(entry.class, Class::Purge | Class::Closed | Class::Internal) {
                assert!(catalog.get(id).is_none(), "{id}");
            }
        }
    }

    #[test]
    fn staff_and_payments_are_beyond_the_read_scopes() {
        let catalog = catalog();
        for scope in ["read", "partners_titles"] {
            for id in ids(&catalog, scope) {
                assert!(
                    !id.starts_with("staff_") && !id.starts_with("finance_employee_payment_"),
                    "{id} is reachable by {scope}"
                );
            }
            for operation in catalog.reachable(scope) {
                assert!(
                    ![
                        "/employees",
                        "/time-punches",
                        "/time-sheets",
                        "/employee-payments"
                    ]
                    .iter()
                    .any(|prefix| operation.path.starts_with(prefix)),
                    "{} is reachable by {scope}",
                    operation.id
                );
            }
        }
    }

    #[test]
    fn secrets_sessions_audit_and_payment_accounts_are_beyond_the_read_scopes() {
        let catalog = catalog();
        for scope in ["read", "partners_titles"] {
            let reachable = ids(&catalog, scope);
            for id in [
                "auth_session_list",
                "auth_integration_key_list",
                "audit_request_record_list",
                "party_partner_payment_account_list",
                "party_member_list",
                "fiscal_profile_get",
            ] {
                assert!(!reachable.contains(&id), "{id} is reachable by {scope}");
            }
        }
        for id in [
            "fiscal_invoice_download_pdf",
            "tasks_attachment_file",
            "party_company_list",
        ] {
            assert!(catalog.get(id).is_none(), "{id} is reachable");
        }
    }

    #[test]
    fn a_write_route_accepts_only_the_declared_query() {
        let catalog = catalog();
        let id = Uuid::now_v7();
        let route = format!("/purchase-requests/{id}/quotes/{}", Uuid::now_v7());
        assert!(catalog.write_route("DELETE", &format!("{route}?version=3"), "full"));
        assert!(catalog.write_route("DELETE", &route, "full"));
        assert!(!catalog.write_route("DELETE", &format!("{route}?other=3"), "full"));
        assert!(!catalog.write_route("DELETE", &format!("{route}?version=3"), "read"));
    }

    #[test]
    fn every_write_has_a_known_method_and_a_label() {
        for operation in catalog().operations().filter(|o| o.is_write()) {
            assert_ne!(operation.method, "get", "{}", operation.id);
            assert!(!operation.label.is_empty(), "{}", operation.id);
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
