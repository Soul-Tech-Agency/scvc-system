use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::operations::{Class, Delete, Entry, Operations};

pub const OPENAPI: &str = include_str!("../../openapi.json");

const WHOAMI_ONLY: &str = "party_user_get";

/// The `full_read` POSTs offered through the `read` tool (ADR 0042 amendment #140 A15.1), each
/// with its own decision; only a company consented `full` reaches them.
pub const POST_READ_TOOLS: [&str; 1] = ["finance_title_not_charged_preview"];

pub fn is_post_read_tool(operation_id: &str) -> bool {
    POST_READ_TOOLS.contains(&operation_id)
}

/// Body fields an enricher fills with what its preview shows (ADR 0034 D9.1), that the API no
/// longer reads, or that only a person answers: never shown to the model, and refused as unknown
/// when it sends them.
pub const FILLED_FIELDS: [(&str, &[&str]); 6] = [
    (
        "finance_input_purchase_register",
        &["fiscal_invoice_id", "confirm_duplicate"],
    ),
    (
        "finance_service_statement_register",
        &["contract_version", "total"],
    ),
    (
        "finance_purchase_register",
        &["over_contract_quantity", "confirm_negative_balance"],
    ),
    ("finance_purchase_update", &["over_contract_quantity"]),
    (
        "finance_sale_cancel",
        &["purpose", "reason", "recipient_id"],
    ),
    ("inventory_movement_reverse", &["scope"]),
];

/// The second permission of a read that asks for both. Its 403 text can't say it: "Missing `a` or
/// `b`" is also how the invoice imports, open to who has either one, are described.
const ALSO_NEEDED: &[(&str, &str)] = &[
    ("finance_guide_list", "title:read"),
    ("finance_offset_encontro_author_list", "title:read"),
    ("finance_offset_list", "title:read"),
    ("finance_sale_allocation_suggestion", "contract:read"),
    ("weighing_ticket_covering_exit_list", "ticket:read"),
];

/// `None` for an optional body with no field left: the operation then takes no body.
fn without_filled_fields(operation_id: &str, mut body: Value) -> Option<Value> {
    let Some((_, filled)) = FILLED_FIELDS.iter().find(|(id, _)| *id == operation_id) else {
        return Some(body);
    };
    let object = if body["oneOf"][0].is_object() {
        &mut body["oneOf"][0]
    } else {
        &mut body
    };
    if let Some(properties) = object["properties"].as_object_mut() {
        properties.retain(|name, _| !filled.contains(&name.as_str()));
        if properties.is_empty() {
            return None;
        }
    }
    if let Some(required) = object["required"].as_array_mut() {
        required.retain(|name| !name.as_str().is_some_and(|name| filled.contains(&name)));
    }
    Some(body)
}

// shortcut: copied from each module's COMPANY_KINDS (drying, weighing serve only grain merchants); update when a module's kinds change.
const GRAIN_MERCHANT_ONLY: &[&str] = &["drying", "weighing"];

const SERVICE_CONTRACT_PATHS: &[&str] = &[
    "/service-contracts",
    "/service-statements",
    "/waiver-shortfall-charges",
];

pub fn is_service_contract_path(path: &str) -> bool {
    SERVICE_CONTRACT_PATHS.iter().any(|prefix| {
        path.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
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
    /// The operation's own description (its guidance for the model), when any.
    pub description: Option<String>,
    /// All of them, and none when the member's own part decides.
    pub permissions: Vec<String>,
    pub params: Vec<Param>,
    pub method: String,
    pub class: Class,
    pub delete: Delete,
    pub label: String,
    pub body: Option<Value>,
}

impl Operation {
    pub fn serves(&self, company_kind: &str) -> bool {
        company_kind == "grain_merchant"
            || !(GRAIN_MERCHANT_ONLY.contains(&self.module.as_str())
                || is_service_contract_path(&self.path))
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

    pub fn is_post_read(&self) -> bool {
        self.class == Class::FullRead && self.method == "post" && is_post_read_tool(&self.id)
    }

    pub fn describe_full(&self) -> Value {
        let mut described = self.describe();
        described["label"] = json!(self.label);
        described["method"] = json!(self.method.to_uppercase());
        described["kind"] = json!(if self.is_write() { "write" } else { "read" });
        if let Some(description) = &self.description {
            described["description"] = json!(description);
        }
        if let Some(body) = &self.body {
            described["body"] = body.clone();
        }
        described
    }

    pub fn has_query(&self, name: &str) -> bool {
        self.params
            .iter()
            .any(|param| param.location == "query" && param.name == name)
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

pub(crate) fn invalid(name: &str) -> String {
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
const CAMERAS_MODULE: &str = "monitoring";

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
                if id == WHOAMI_ONLY || crate::privacy::is_employee_operation(id) {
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
                let created = &operation["responses"]["201"];
                let result = if ok.is_null() || created.is_null() || !takes_retries(operation) {
                    ok
                } else {
                    created
                };
                let returns_json = ok["content"]
                    .as_object()
                    .is_some_and(|content| content.contains_key("application/json"));
                let json_body = operation["requestBody"]["content"]["application/json"]
                    .get("schema")
                    .is_some();
                let wanted = if method == "get" {
                    class.is_read() && returns_json
                } else if method == "post" && is_post_read_tool(id) {
                    class == Class::FullRead && returns_json && json_body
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
                    .and_then(|schema| without_filled_fields(id, inline(doc, schema, 0)));
                operations.insert(
                    id.to_owned(),
                    Operation {
                        id: id.to_owned(),
                        path: path.clone(),
                        module: operation["tags"][0].as_str().unwrap_or_default().to_owned(),
                        summary: result["description"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                        description: operation["description"]
                            .as_str()
                            .filter(|text| !text.is_empty())
                            .map(str::to_owned),
                        permissions: permission(&operation["responses"]["403"]["description"])
                            .into_iter()
                            .chain(
                                ALSO_NEEDED
                                    .iter()
                                    .filter(|(needing, _)| *needing == id)
                                    .map(|(_, needed)| (*needed).to_owned()),
                            )
                            .collect(),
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

    pub fn without_cameras(mut self) -> Self {
        self.operations
            .retain(|_, operation| operation.module != CAMERAS_MODULE);
        self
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

const MAX_REF_DEPTH: usize = 8;

/// Inlines `$ref`s up to `MAX_REF_DEPTH` hops; a reference repeated on its own path becomes `{}`.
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

/// Whether the operation answers a retry with its 200 (`Idempotency-Key`).
fn takes_retries(operation: &Value) -> bool {
    operation["parameters"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|param| param["in"] == "header" && param["name"] == "Idempotency-Key")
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
    let description = description.as_str()?;
    if description.starts_with("Without `") {
        return None;
    }
    description
        .split('`')
        .skip(1)
        .step_by(2)
        .find(|part| part.contains(':') && !part.contains(' '))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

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
        let methods = methods_by_id();
        for scope in ["read", "partners_titles", "full"] {
            let mut expected: Vec<&str> = classes
                .iter()
                .filter(|(id, _)| id.as_str() != WHOAMI_ONLY)
                .filter(|(id, entry)| {
                    !entry.class.is_read()
                        || methods.get(id.as_str()).map(String::as_str) == Some("get")
                        || is_post_read_tool(id)
                })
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
    fn an_operation_without_retries_is_summed_up_by_its_200() {
        let doc: Value = serde_json::from_str(OPENAPI).unwrap();

        assert_eq!(
            json!(catalog().get("weighing_ticket_revert").unwrap().summary),
            doc["paths"]["/tickets/{id}/revert"]["post"]["responses"]["200"]["description"]
        );
    }

    #[test]
    fn a_register_is_summed_up_by_what_it_creates_not_by_its_replay() {
        let doc: Value = serde_json::from_str(OPENAPI).unwrap();
        let created = &doc["paths"]["/settlements"]["post"]["responses"]["201"]["description"];

        let catalog = catalog();

        assert_eq!(
            &json!(catalog.get("finance_settlement_register").unwrap().summary),
            created
        );
        assert_eq!(
            catalog.get("finance_category_register").unwrap().summary,
            ""
        );
    }

    fn methods_by_id() -> BTreeMap<String, String> {
        let doc: Value = serde_json::from_str(OPENAPI).unwrap();
        let mut methods = BTreeMap::new();
        for item in doc["paths"].as_object().unwrap().values() {
            for method in METHODS {
                if let Some(id) = item[method]["operationId"].as_str() {
                    methods.insert(id.to_owned(), method.to_owned());
                }
            }
        }
        methods
    }

    #[test]
    fn the_post_read_tools_hold_only_the_not_charged_preview() {
        assert_eq!(POST_READ_TOOLS, ["finance_title_not_charged_preview"]);
    }

    #[test]
    fn each_post_read_tool_is_a_full_read_post_with_a_json_body_and_never_preview_only() {
        let catalog = catalog();
        let methods = methods_by_id();
        for id in POST_READ_TOOLS {
            assert_eq!(catalog.class_of(id), Some(Class::FullRead), "{id}");
            assert_eq!(methods.get(id).map(String::as_str), Some("post"), "{id}");
            assert!(!crate::enrichers::PREVIEW_ONLY.contains(&id), "{id}");
            let operation = catalog.get(id).unwrap();
            assert!(operation.is_post_read(), "{id}");
            assert!(!operation.is_write(), "{id}");
            assert!(
                operation.body.as_ref().is_some_and(Value::is_object),
                "{id}"
            );
        }
    }

    #[test]
    fn every_full_read_post_is_preview_only_or_a_post_read_tool_never_both() {
        let classes = Operations::embedded().unwrap();
        let methods = methods_by_id();
        let posts: Vec<&str> = classes
            .iter()
            .filter(|(_, entry)| entry.class.is_read())
            .filter(|(id, _)| methods.get(id.as_str()).map(String::as_str) == Some("post"))
            .map(|(id, _)| id.as_str())
            .collect();
        assert!(!posts.is_empty());
        for id in posts {
            assert!(
                crate::enrichers::PREVIEW_ONLY.contains(&id) != is_post_read_tool(id),
                "{id}"
            );
        }
        let catalog = catalog();
        for id in crate::enrichers::PREVIEW_ONLY {
            assert!(catalog.get(id).is_none(), "{id}");
        }
    }

    #[test]
    fn the_not_charged_preview_is_offered_only_to_a_full_company() {
        let catalog = catalog();
        let id = "finance_title_not_charged_preview";
        assert!(ids(&catalog, "full").contains(&id));
        for scope in ["read", "partners_titles"] {
            assert!(!ids(&catalog, scope).contains(&id), "{scope}");
        }
    }

    #[test]
    fn the_not_charged_preview_is_no_write_route_and_no_get_read() {
        let catalog = catalog();
        let path = format!("/titles/{}/not-charged/preview", Uuid::now_v7());
        for scope in ["read", "partners_titles", "full"] {
            assert!(!catalog.write_route("POST", &path, scope), "{scope}");
            assert!(
                catalog
                    .read_at("/titles/{id}/not-charged/preview", scope)
                    .is_none(),
                "{scope}"
            );
        }
    }

    #[test]
    fn no_scope_offers_employees_the_time_clock_or_the_payroll() {
        let catalog = catalog();
        let classes = Operations::embedded().unwrap();
        let employee_ids: Vec<&str> = classes
            .iter()
            .map(|(id, _)| id.as_str())
            .filter(|id| crate::privacy::is_employee_operation(id))
            .collect();
        assert!(employee_ids.contains(&"staff_time_punch_list"));
        assert!(employee_ids.contains(&"payroll_run_get"));
        assert!(employee_ids.contains(&"finance_employee_payment_list"));
        for id in &employee_ids {
            assert!(
                matches!(classes.get(id).unwrap().class, Class::Closed | Class::Purge),
                "{id} must stay closed (AC-8c)"
            );
            assert!(catalog.get(id).is_none(), "{id}");
        }
        for scope in ["read", "partners_titles", "full"] {
            let offered = ids(&catalog, scope);
            assert!(
                offered
                    .iter()
                    .all(|id| !crate::privacy::is_employee_operation(id)),
                "{scope}"
            );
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
        for scope in ["read", "partners_titles", "full"] {
            for id in ids(&catalog, scope) {
                assert!(
                    !id.starts_with("staff_") && !id.starts_with("finance_employee_payment_"),
                    "{id} is reachable by {scope}"
                );
            }
            for operation in catalog.reachable(scope) {
                let exempt = operation.method.eq_ignore_ascii_case("GET")
                    && ["/payroll/charge-profiles", "/payroll/cost-centers"]
                        .contains(&operation.path.as_str());
                assert!(
                    exempt
                        || ![
                            "/absences",
                            "/employees",
                            "/time-punches",
                            "/time-sheets",
                            "/employee-payments",
                            "/repeating-salary-lines",
                            "/payroll",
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
            "procurement_quote_file_file",
            "procurement_quote_file_preview",
            "procurement_quote_file_remove",
            "procurement_quote_file_send",
            "tasks_task_file_file",
            "tasks_task_file_list",
            "tasks_task_file_preview",
            "tasks_task_file_remove",
            "tasks_task_file_send",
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
        assert_eq!(partners.permissions, ["partner:read"]);
        assert_eq!(partners.path, "/partners");
        assert!(catalog.get("finance_title_list").is_some());
        assert!(catalog.get("inventory_stock_balance_list").is_some());
    }

    #[test]
    fn the_assistant_reads_the_guides_and_never_writes_them() {
        let catalog = catalog();
        let offered: Vec<_> = catalog
            .reachable("full")
            .filter(|operation| operation.path.starts_with("/purchase-withholdings"))
            .collect();
        assert!(offered.iter().all(|operation| !operation.is_write()));
        for (id, needed) in [
            ("finance_guide_list", &["purchase:read", "title:read"][..]),
            ("finance_guide_waiting_for_note_list", &["purchase:read"]),
        ] {
            let read = offered.iter().find(|operation| operation.id == id);
            assert_eq!(read.unwrap().permissions, needed, "{id}");
        }
    }

    #[test]
    fn a_read_that_asks_for_two_permissions_names_the_second_in_its_refusal() {
        let catalog = catalog();
        let doc: Value = serde_json::from_str(OPENAPI).unwrap();
        for (id, needed) in ALSO_NEEDED {
            let operation = catalog.get(id).unwrap();
            assert_eq!(operation.permissions.len(), 2, "{id}");
            let refusal = &doc["paths"][&operation.path][&operation.method]["responses"]["403"];
            let text = refusal["description"].as_str().unwrap();
            assert!(text.contains(&format!("or `{needed}`")), "{id}: {text}");
        }
        let either = catalog.get("fiscal_invoice_import_list").unwrap();
        assert_eq!(either.permissions, ["invoice:create"]);
    }

    #[test]
    fn every_offered_read_that_names_two_permissions_says_which_it_needs() {
        let catalog = catalog();
        let doc: Value = serde_json::from_str(OPENAPI).unwrap();
        let open_to_either = ["fiscal_invoice_import_get", "fiscal_invoice_import_list"];

        for operation in catalog.operations().filter(|o| !o.is_write()) {
            let refusal = &doc["paths"][&operation.path][&operation.method]["responses"]["403"];
            let text = refusal["description"].as_str().unwrap_or_default();
            let names_two = text
                .strip_prefix("Missing `")
                .and_then(|rest| rest.split_once('`'))
                .is_some_and(|(_, rest)| rest.starts_with(" or `"));

            assert!(
                !names_two
                    || operation.permissions.len() == 2
                    || open_to_either.contains(&operation.id.as_str()),
                "{}: {text}",
                operation.id
            );
        }
    }

    #[test]
    fn an_operation_open_to_a_responsible_is_offered_without_a_permission() {
        let spec: Value = serde_json::from_str(OPENAPI).unwrap();
        let conditional: BTreeSet<&str> = spec["paths"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|path| path.as_object().unwrap().values())
            .filter(|operation| {
                operation["responses"]["403"]["description"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("Without `"))
            })
            .filter_map(|operation| operation["operationId"].as_str())
            .collect();

        assert_eq!(
            conditional,
            BTreeSet::from([
                "procurement_purchase_request_get",
                "procurement_purchase_request_list",
                "procurement_purchase_request_mark",
                "procurement_purchase_request_register",
                "procurement_purchase_request_unmark",
                "procurement_quote_file_file",
                "procurement_quote_file_list",
                "procurement_quote_file_preview",
                "procurement_quote_file_remove",
                "procurement_quote_file_send",
                "procurement_quote_register",
                "procurement_quote_update",
                "tasks_attachment_file",
                "tasks_attachment_preview",
                "tasks_observation_get",
                "tasks_routine_run_conclude",
                "tasks_routine_run_get",
                "tasks_task_change_status",
                "tasks_task_comment_get",
                "tasks_task_comment_register",
                "tasks_task_file_file",
                "tasks_task_file_list",
                "tasks_task_file_preview",
                "tasks_task_file_remove",
                "tasks_task_file_send",
                "tasks_task_get",
                "tasks_task_seen",
                "tasks_task_step_list",
                "tasks_task_step_register",
                "tasks_task_step_remove",
                "tasks_task_step_update",
                "tasks_task_timeline_list",
            ])
        );
        let catalog = catalog();
        for id in [
            "procurement_purchase_request_get",
            "procurement_purchase_request_list",
            "procurement_purchase_request_mark",
            "procurement_purchase_request_register",
            "procurement_purchase_request_unmark",
            "procurement_quote_file_list",
            "procurement_quote_register",
            "procurement_quote_update",
            "tasks_observation_get",
            "tasks_routine_run_conclude",
            "tasks_routine_run_get",
            "tasks_task_change_status",
            "tasks_task_comment_get",
            "tasks_task_comment_register",
            "tasks_task_comment_update",
            "tasks_task_get",
            "tasks_task_seen",
            "tasks_task_step_list",
            "tasks_task_step_register",
            "tasks_task_step_remove",
            "tasks_task_step_update",
            "tasks_task_timeline_list",
        ] {
            assert!(catalog.get(id).unwrap().permissions.is_empty(), "{id}");
        }
    }

    #[test]
    fn a_text_that_only_names_a_permission_still_requires_it() {
        for (text, code) in [
            ("Missing `quote:create` (`forbidden`)", "quote:create"),
            (
                "Missing `payroll:create` or `payroll:read` (`forbidden`)",
                "payroll:create",
            ),
        ] {
            assert_eq!(permission(&json!(text)).as_deref(), Some(code), "{text}");
        }
        assert_eq!(
            permission(&json!("Without `quote:create`: a request (`forbidden`)")),
            None
        );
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
    fn the_service_contract_operations_are_hidden_from_farms() {
        let catalog = catalog();
        let service: Vec<&Operation> = catalog
            .operations()
            .filter(|operation| {
                operation.id.starts_with("finance_service_")
                    || operation.id.starts_with("finance_waiver_shortfall_charge_")
            })
            .collect();

        assert_eq!(service.len(), 20);
        for operation in service {
            assert!(!operation.serves("farm"), "{}", operation.id);
            assert!(operation.serves("grain_merchant"), "{}", operation.id);
        }
        assert!(catalog.get("finance_title_list").unwrap().serves("farm"));
        assert!(!is_service_contract_path("/service-contractsx"));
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

    fn components(schemas: Value) -> Value {
        json!({ "components": { "schemas": schemas } })
    }

    fn body(doc: &Value) -> Value {
        inline(doc, &json!({ "$ref": "#/components/schemas/Body" }), 0)
    }

    #[test]
    fn an_array_of_objects_keeps_the_enum_of_its_items_at_any_depth() {
        let doc = components(json!({
            "Body": { "type": "object", "properties": {
                "rows": { "type": "array", "items": { "$ref": "#/components/schemas/Row" } } } },
            "Row": { "type": "object", "properties": { "who": { "$ref": "#/components/schemas/Ref" } } },
            "Ref": { "type": "object", "properties": { "kind": { "$ref": "#/components/schemas/Kind" } } },
            "Kind": { "type": "string", "enum": ["member", "employee"] },
        }));

        let kind =
            &body(&doc)["properties"]["rows"]["items"]["properties"]["who"]["properties"]["kind"];

        assert_eq!(
            kind,
            &json!({ "type": "string", "enum": ["member", "employee"] })
        );
    }

    #[test]
    fn a_nested_object_keeps_its_innermost_field() {
        let doc = components(json!({
            "Body": { "type": "object", "properties": { "b": { "$ref": "#/components/schemas/B" } } },
            "B": { "type": "object", "properties": { "c": { "$ref": "#/components/schemas/C" } } },
            "C": { "type": "object", "properties": { "d": { "$ref": "#/components/schemas/D" } } },
            "D": { "type": "string", "format": "date" },
        }));

        let d = &body(&doc)["properties"]["b"]["properties"]["c"]["properties"]["d"];

        assert_eq!(d, &json!({ "type": "string", "format": "date" }));
    }

    #[test]
    fn a_nested_array_keeps_the_limits_of_its_cells() {
        let doc = components(json!({
            "Body": { "type": "object", "properties": { "grid": { "type": "array",
                "items": { "type": "array", "items": { "$ref": "#/components/schemas/Cell" } } } } },
            "Cell": { "type": "object", "properties": { "v": { "$ref": "#/components/schemas/V" } } },
            "V": { "type": "integer", "minimum": 0 },
        }));

        let cell = &body(&doc)["properties"]["grid"]["items"]["items"];

        assert_eq!(
            cell["properties"]["v"],
            json!({ "type": "integer", "minimum": 0 })
        );
    }

    #[test]
    fn a_recursive_schema_is_cut_where_it_repeats_and_stays_small() {
        let doc = components(json!({
            "Body": { "$ref": "#/components/schemas/Node" },
            "Node": { "type": "object", "properties": {
                "children": { "type": "array", "items": { "$ref": "#/components/schemas/Node" } },
                "parent": { "$ref": "#/components/schemas/Node" },
                "other": { "$ref": "#/components/schemas/Other" },
                "name": { "type": "string" } } },
            "Other": { "type": "object", "properties": { "back": { "$ref": "#/components/schemas/Node" } } },
        }));

        let node = body(&doc);

        assert_eq!(node["properties"]["name"], json!({ "type": "string" }));
        assert_eq!(node["properties"]["children"]["items"], json!({}));
        assert_eq!(node["properties"]["parent"], json!({}));
        assert_eq!(node["properties"]["other"]["properties"]["back"], json!({}));
        assert!(node.to_string().len() < 400, "{node}");
    }

    #[test]
    fn a_chain_of_references_stops_after_the_maximum_depth() {
        let mut schemas = Map::new();
        for level in 0..20 {
            schemas.insert(
                format!("R{level}"),
                json!({ "type": "object", "properties": {
                    "next": { "$ref": format!("#/components/schemas/R{}", level + 1) } } }),
            );
        }
        let doc = components(Value::Object(schemas));

        let mut node = inline(&doc, &json!({ "$ref": "#/components/schemas/R0" }), 0);
        let mut followed = 0;
        while node["properties"]["next"].is_object() && node["properties"]["next"] != json!({}) {
            node = node["properties"]["next"].take();
            followed += 1;
        }

        assert_eq!(followed + 1, MAX_REF_DEPTH);
    }

    fn empty_nodes(value: &Value, at: &str, found: &mut Vec<String>) {
        match value {
            Value::Object(fields) => {
                for (key, child) in fields {
                    let here = format!("{at}.{key}");
                    if matches!(
                        key.as_str(),
                        "type" | "enum" | "items" | "properties" | "format"
                    ) && child.as_object().is_some_and(Map::is_empty)
                    {
                        found.push(here.clone());
                    }
                    empty_nodes(child, &here, found);
                }
            }
            Value::Array(items) => items
                .iter()
                .enumerate()
                .for_each(|(index, item)| empty_nodes(item, &format!("{at}[{index}]"), found)),
            _ => {}
        }
    }

    #[test]
    fn why_the_grain_of_a_canceled_sale_left_is_never_asked_of_the_assistant() {
        let catalog = catalog();
        let doc: Value = serde_json::from_str(OPENAPI).unwrap();
        let body = &doc["paths"]["/sales/{id}/cancel"]["post"]["requestBody"];
        assert!(body.is_object());

        assert!(catalog.get("finance_sale_cancel").unwrap().body.is_none());
        assert!(
            catalog
                .get("inventory_movement_reverse")
                .unwrap()
                .body
                .is_some()
        );
    }

    #[test]
    fn no_write_body_of_the_catalog_has_an_empty_type_or_enum_node() {
        let catalog = catalog();
        let mut found = Vec::new();
        let mut bodies = 0;
        for operation in catalog.operations() {
            if let Some(body) = &operation.body {
                bodies += 1;
                empty_nodes(body, &operation.id, &mut found);
            }
        }
        for tool in crate::writes::WRITE_TOOLS {
            empty_nodes(&tool.input_schema(), tool.name, &mut found);
        }

        assert!(bodies > 100, "{bodies}");
        assert!(found.is_empty(), "{found:#?}");
        let responsibles = &catalog
            .get("tasks_task_register")
            .unwrap()
            .body
            .as_ref()
            .unwrap()["properties"]["responsibles"]["items"]["properties"]["kind"];
        assert_eq!(responsibles["enum"], json!(["member", "employee"]));
    }

    fn property_names(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(fields) => {
                if let Some(properties) = fields.get("properties").and_then(Value::as_object) {
                    found.extend(properties.keys().cloned());
                }
                fields
                    .values()
                    .for_each(|child| property_names(child, found));
            }
            Value::Array(items) => items.iter().for_each(|item| property_names(item, found)),
            _ => {}
        }
    }

    #[test]
    fn undoing_one_receipt_of_an_input_purchase_is_never_offered_to_the_assistant() {
        let catalog = catalog();
        let reversal = catalog.get("inventory_movement_reverse").unwrap();
        let mut offered = Vec::new();

        property_names(reversal.body.as_ref().unwrap(), &mut offered);

        offered.sort();
        assert_eq!(offered, ["confirm_negative_balance", "reason"]);
    }

    #[test]
    fn a_field_out_of_a_connections_reach_stays_hidden_at_every_depth() {
        let doc = json!({
            "paths": {
                "/widgets": { "post": { "operationId": "widgets_register", "tags": ["widgets"],
                    "requestBody": { "content": { "application/json": {
                        "schema": { "$ref": "#/components/schemas/Body" } } } },
                    "responses": { "200": { "description": "ok" } } } },
                "/widgets/{id}/account": { "patch": { "operationId": "widgets_account_update",
                    "tags": ["widgets"],
                    "requestBody": { "content": { "application/json": {
                        "schema": { "$ref": "#/components/schemas/Secret" } } } },
                    "responses": { "200": { "description": "ok" } } } },
            },
            "components": { "schemas": {
                "Body": { "type": "object", "properties": { "a": { "$ref": "#/components/schemas/A" } } },
                "A": { "type": "object", "properties": { "b": { "$ref": "#/components/schemas/B" } } },
                "B": { "type": "object", "properties": { "c": { "$ref": "#/components/schemas/C" } } },
                "C": { "type": "object", "properties": { "label": { "type": "string" } } },
                "Secret": { "type": "object", "properties": { "a": { "$ref": "#/components/schemas/A" },
                    "x": { "$ref": "#/components/schemas/X" } } },
                "X": { "type": "object", "properties": { "y": { "$ref": "#/components/schemas/Y" } } },
                "Y": { "type": "object", "properties": { "payment_account_secret": { "type": "string" } } },
            } },
        });
        let classes = Operations::parse(
            "widgets_register write - Cadastrar\nwidgets_account_update closed - Conta\n",
        )
        .unwrap();
        let synthetic = Catalog::from_openapi(&doc, classes);

        assert!(synthetic.get("widgets_account_update").is_none());
        let register = synthetic.get("widgets_register").unwrap().describe_full();
        assert_eq!(
            register["body"]["properties"]["a"]["properties"]["b"]["properties"]["c"]["properties"]
                ["label"],
            json!({ "type": "string" })
        );
        assert!(
            !register.to_string().contains("payment_account"),
            "{register}"
        );
        assert!(ids(&synthetic, "read").is_empty());

        let embedded = catalog();
        for scope in ["read", "full"] {
            for operation in embedded.reachable(scope) {
                let mut names = Vec::new();
                property_names(&operation.describe_full(), &mut names);
                let leaked: Vec<&String> = names
                    .iter()
                    .filter(|name| {
                        ["payment_account", "password", "secret", "totp", "pix"]
                            .iter()
                            .any(|word| name.contains(word))
                    })
                    .collect();
                assert!(leaked.is_empty(), "{scope} {}: {leaked:?}", operation.id);
            }
        }
        assert!(
            embedded
                .reachable("read")
                .all(|operation| !operation.is_write())
        );
    }

    const CATALOG_CEILING: usize = 340_000;
    const BODY_CEILING: usize = 8_192;

    #[test]
    fn the_whole_catalog_stays_under_its_size_ceiling() {
        let catalog = catalog();
        let mut total = 0;
        for operation in catalog.operations() {
            total += operation.describe_full().to_string().len();
            let body = operation
                .body
                .as_ref()
                .map_or(0, |body| body.to_string().len());
            assert!(body <= BODY_CEILING, "{}: {body} bytes", operation.id);
        }
        for tool in crate::writes::WRITE_TOOLS {
            total += tool.input_schema().to_string().len();
        }

        assert!(
            total <= CATALOG_CEILING,
            "the catalog the model receives grew to {total} bytes; find the schema that exploded, or raise the ceiling on purpose"
        );
    }
}
