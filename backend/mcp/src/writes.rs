use std::sync::LazyLock;

use reqwest::{Method, StatusCode};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::api::{ApiResponse, Identity, SEFAZ_TIMEOUT, TIMEOUT, TOO_MANY, ToolFailure};
use crate::catalog::{OPENAPI, inline};
use crate::corrections::Batch;
use crate::enrichers;
use crate::privacy::{self, Employees};
use crate::tools::Assistant;

pub const WRITE_SCOPE: &str = "partners_titles";
pub const MAX_ITEMS: usize = 100;
pub const WRITES_PER_HOUR: u32 = 300;
const HOUR: Option<u64> = Some(3600);
pub const UNCONFIRMED: &str = "Não confirmado; confira na tela.";
pub(crate) const NO_EMPLOYEES: &str = "O assistente não cadastra nem edita funcionários.";
pub(crate) const ONLY_MANUAL: &str = "O assistente só edita contas lançadas à mão. Edite as contas geradas por uma operação na tela.";
const EXPIRED: &str = "confirmation_expired";
const UNKNOWN: &str = "confirmation_unknown";
const STOPPING: [&str; 4] = [
    "confirmation_changed",
    EXPIRED,
    "confirmation_used",
    "confirmation_refused",
];

pub struct WriteTool {
    pub name: &'static str,
    pub description: &'static str,
    resource: &'static str,
    create: &'static str,
    update: &'static str,
}

pub const PARTNERS: WriteTool = WriteTool {
    name: "party_preview_partners",
    description: "Obsoleta, use preview_write. Prévia de cadastro e edição de parceiros (produtores, clientes, fornecedores, transportadoras, \
corretores, motoristas, cerealistas; nunca funcionários). Não grava nada: devolve cada item como será salvo \
(numa edição, o antes e o depois) e uma confirmação válida por 10 minutos. Mostre a prévia ao membro e só \
depois chame apply_confirmed com o objeto apply, sem mudar nada. Campo que a fonte não mostra é perguntado ao \
membro, nunca inventado. CPF/CNPJ e telefone podem ficar em branco: o parceiro é salvo como cadastro \
incompleto, sem bloquear; não insista neles. Sem CPF/CNPJ, pergunte se é pessoa física ou jurídica e envie \
person_kind (individual ou company). Depois de salvar um cadastro incompleto, lembre o membro: Cadastro \
incompleto: lembre de preencher CPF/CNPJ e telefone. Até 100 itens.",
    resource: "/partners",
    create: "party_partner_register",
    update: "party_partner_update",
};

pub const TITLES: WriteTool = WriteTool {
    name: "finance_preview_titles",
    description: "Obsoleta, use preview_write. Prévia de lançamento e edição de contas a pagar e a receber lançadas à mão (kind payable ou \
receivable), com parceiro (opcional só na conta a pagar; sem parceiro aparece como Sem favorecido), categoria, descrição e parcelas (valor em centavos e vencimento). Nunca para \
funcionários. Não grava nada: devolve cada item como será salvo (numa edição, o antes e o depois) e uma \
confirmação válida por 10 minutos. Mostre a prévia ao membro e só depois chame apply_confirmed com o objeto \
apply, sem mudar nada. Campo que a fonte não mostra é perguntado ao membro, nunca inventado. Para uma conta de \
um parceiro novo, cadastre o parceiro numa prévia e confirme antes; depois faça a prévia das contas. Até 100 itens.",
    resource: "/titles",
    create: "finance_title_register",
    update: "finance_title_update",
};

pub const WRITE_TOOLS: [&WriteTool; 2] = [&PARTNERS, &TITLES];

pub fn can_write(identity: &Identity) -> bool {
    identity
        .companies
        .iter()
        .any(|company| allows_writes(&company.scope))
}

pub fn can_write_here(identity: &Identity) -> bool {
    allows_writes(&identity.scope)
}

fn allows_writes(scope: &str) -> bool {
    scope
        .split(' ')
        .any(|scope| scope == WRITE_SCOPE || scope == "full")
}

static DOC: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(OPENAPI).unwrap_or_default());

fn operation(id: &str) -> Option<(String, String, Value)> {
    let doc = &*DOC;
    let (path, method, operation) = doc["paths"]
        .as_object()?
        .iter()
        .flat_map(|(path, item)| {
            item.as_object()
                .into_iter()
                .flatten()
                .map(move |(method, operation)| (path, method, operation))
        })
        .find(|(_, _, operation)| operation["operationId"] == id)?;
    let schema = &operation["requestBody"]["content"]["application/json"]["schema"];
    Some((method.to_uppercase(), path.clone(), inline(doc, schema, 0)))
}

impl WriteTool {
    pub fn input_schema(&self) -> Value {
        let body = |id| {
            operation(id)
                .map(|(_, _, schema)| schema)
                .unwrap_or_default()
        };
        json!({
            "type": "object",
            "required": ["items"],
            "properties": {
                "items": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": MAX_ITEMS,
                    "items": {
                        "oneOf": [
                            {
                                "type": "object",
                                "required": ["action", "body"],
                                "properties": {
                                    "action": { "const": "create" },
                                    "body": body(self.create),
                                },
                            },
                            {
                                "type": "object",
                                "required": ["action", "id", "body"],
                                "properties": {
                                    "action": { "const": "update" },
                                    "id": { "type": "string", "format": "uuid" },
                                    "body": body(self.update),
                                },
                            },
                        ],
                    },
                },
            },
        })
    }
}

pub fn preview_schema() -> Value {
    json!({
        "type": "object",
        "required": ["items"],
        "properties": {
            "items": {
                "type": "array",
                "minItems": 1,
                "maxItems": MAX_ITEMS,
                "items": {
                    "type": "object",
                    "required": ["operation_id"],
                    "properties": {
                        "operation_id": { "type": "string" },
                        "path_params": { "type": "object", "description": "Parâmetros de caminho, por nome" },
                        "body": { "type": "object" },
                    },
                },
            },
        },
    })
}

pub fn apply_schema() -> Value {
    json!({
        "type": "object",
        "required": ["confirmation", "items"],
        "properties": {
            "confirmation": { "type": "string" },
            "items": {
                "type": "array",
                "minItems": 1,
                "maxItems": MAX_ITEMS,
                "items": {
                    "type": "object",
                    "required": ["method", "path", "body"],
                    "properties": {
                        "method": { "type": "string" },
                        "path": { "type": "string" },
                        "body": { "type": ["object", "null"] },
                        "summary": { "type": "array", "items": { "type": "string" } },
                    },
                },
            },
        },
    })
}

fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let fields: Vec<String> = keys
                .into_iter()
                .map(|key| format!("{}:{}", Value::String(key.clone()), canonical(&map[key])))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", items.join(","))
        }
        scalar => scalar.to_string(),
    }
}

fn sha256(value: &Value) -> String {
    Sha256::digest(canonical(value).as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn batch_sha256(items: &[Value]) -> String {
    let hashes: Vec<Value> = items
        .iter()
        .map(|item| {
            Value::String(sha256(&json!({
                "method": item["method"].as_str().unwrap_or_default().to_uppercase(),
                "path": item["path"],
                "body": item["body"],
            })))
        })
        .collect();
    if items
        .iter()
        .all(|item| item.get("summary").is_none_or(Value::is_null))
    {
        return sha256(&Value::Array(hashes));
    }
    let summary: Vec<Value> = items
        .iter()
        .map(|item| match &item["summary"] {
            Value::Null => json!([]),
            lines => lines.clone(),
        })
        .collect();
    sha256(&json!({ "items": hashes, "summary": summary }))
}

pub(crate) fn is_employee_type(body: &Value) -> bool {
    body["types"]
        .as_array()
        .is_some_and(|types| types.iter().any(|kind| kind == "employee"))
}

pub(crate) fn items_of(arguments: &Map<String, Value>) -> Result<&Vec<Value>, ToolFailure> {
    let items = arguments
        .get("items")
        .and_then(Value::as_array)
        .filter(|items| !items.is_empty())
        .ok_or_else(|| ToolFailure::new("Informe os itens."))?;
    if items.len() > MAX_ITEMS {
        return Err(too_many());
    }
    Ok(items)
}

fn too_many() -> ToolFailure {
    ToolFailure {
        status: Some(StatusCode::TOO_MANY_REQUESTS),
        message: TOO_MANY.to_owned(),
        fixed: true,
    }
}

impl Assistant {
    pub async fn preview(
        &self,
        identity: &Identity,
        tool: &WriteTool,
        arguments: &Map<String, Value>,
    ) -> Result<Value, ToolFailure> {
        let items = items_of(arguments)?;
        let employees = self.employees(identity).await?;
        let mut writes = Vec::with_capacity(items.len());
        let mut shown = Vec::with_capacity(items.len());
        let mut batch = Batch::default();
        for (index, item) in items.iter().enumerate() {
            let at = |message: &str| ToolFailure::new(format!("Item {index}: {message}"));
            let body = item
                .get("body")
                .filter(|body| body.is_object())
                .ok_or_else(|| at("informe body como objeto."))?;
            if privacy::carries_mark(item) {
                return Err(at(privacy::MARKED));
            }
            if is_employee_type(body) {
                return Err(at(NO_EMPLOYEES));
            }
            if body["partner_id"].as_str().is_some_and(|id| {
                employees.mentioned_in(&Map::from_iter([("id".into(), id.into())]))
            }) {
                return Err(at(privacy::UNAVAILABLE));
            }
            let collection = operation(tool.create)
                .map(|(_, path, _)| path)
                .unwrap_or_default();
            let target: Map<String, Value> = item
                .get("id")
                .map(|id| ("id".to_owned(), id.clone()))
                .into_iter()
                .collect();
            if employees.referenced_in(body) || employees.payroll_write(&collection, &target, body)
            {
                return Err(at(privacy::UNAVAILABLE));
            }
            match item["action"].as_str() {
                Some("create") => {
                    let (method, path, _) =
                        operation(tool.create).ok_or_else(|| at("operação indisponível."))?;
                    writes.push(json!({ "method": method, "path": path, "body": body }));
                    let mut entry = json!({ "index": index, "action": "create", "after": body });
                    let mut lines = self
                        .expense_request(
                            identity,
                            &employees,
                            &body["purchase_request_id"],
                            &mut batch,
                        )
                        .await
                        .map_err(|failure| at(&failure.message))?
                        .lines;
                    lines.extend(enrichers::incomplete_line(tool.create, body, None));
                    if !lines.is_empty() {
                        entry["lines"] = json!(lines);
                    }
                    shown.push(entry);
                }
                Some("update") => {
                    let id = item["id"]
                        .as_str()
                        .and_then(|id| Uuid::parse_str(id).ok())
                        .ok_or_else(|| at("informe o id do registro."))?;
                    let (current, removed, body) = self
                        .current(identity, tool, id, body, &employees)
                        .await
                        .map_err(|failure| ToolFailure {
                            status: failure.status,
                            message: at(&failure.message).message,
                            fixed: failure.fixed,
                        })?;
                    if privacy::replaces_mark(&body, &current) {
                        return Err(at(privacy::MARKED));
                    }
                    let before: Map<String, Value> = body
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter(|(key, _)| key.as_str() != "version")
                        .map(|(key, _)| {
                            let value = if removed.contains(key) {
                                json!(privacy::MARK)
                            } else {
                                shown_value(key, &current[key])
                            };
                            (key.clone(), value)
                        })
                        .collect();
                    let (method, _, _) =
                        operation(tool.update).ok_or_else(|| at("operação indisponível."))?;
                    let mut entry = json!({
                        "index": index, "action": "update", "id": id,
                        "name": current["name"].as_str().or(current["description"].as_str()),
                        "before": before, "after": body,
                    });
                    let lines: Vec<String> = crate::enrichers::body_note(tool.update, &body)
                        .map(str::to_owned)
                        .into_iter()
                        .chain(enrichers::incomplete_line(
                            tool.update,
                            &body,
                            Some(&current),
                        ))
                        .collect();
                    if !lines.is_empty() {
                        entry["lines"] = json!(lines);
                    }
                    shown.push(entry);
                    writes.push(json!({
                        "method": method,
                        "path": format!("{}/{id}", tool.resource),
                        "body": body,
                    }));
                }
                _ => return Err(at("action deve ser create ou update.")),
            }
        }
        let mut shown = json!({ "items": shown });
        privacy::check_preview(&shown, &employees).map_err(ToolFailure::new)?;
        let unchanged = shown.clone();
        if privacy::minimize("", &mut shown).is_err() || shown != unchanged {
            return Err(ToolFailure::new(privacy::UNAVAILABLE));
        }
        let issued = self
            .state
            .api
            .post_json(
                identity,
                "/assistant/confirmations",
                &json!({ "tool": tool.name, "items": writes }),
            )
            .await?;
        let confirmation = issued["data"]["confirmation"].clone();
        shown["expires_at"] = issued["data"]["expires_at"].clone();
        shown["apply"] = json!({ "confirmation": confirmation, "items": writes });
        Ok(shown)
    }

    async fn invoice_outcome(
        &self,
        identity: &Identity,
        employees: &Employees,
        operation_id: &str,
        done: &mut Value,
    ) {
        let read = match done["data"]["id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
        {
            Some(id) => self
                .state
                .api
                .get_json(identity, &format!("/invoices/{id}"))
                .await
                .ok(),
            None => None,
        };
        let note = read.and_then(|mut note| {
            privacy::apply("", &mut note, employees)
                .ok()
                .map(|()| note["data"].take())
        });
        let Some(note) = note.filter(Value::is_object) else {
            done["message"] = json!(if operation_id == enrichers::INVOICE_CANCEL {
                CANCEL_UNREAD
            } else {
                NOTE_UNREAD
            });
            return;
        };
        let issue = &note["issue"];
        let answer = issue["answers"]
            .as_array()
            .and_then(|answers| answers.last())
            .cloned()
            .unwrap_or(Value::Null);
        let status = issue["status"].as_str().unwrap_or_default();
        done["invoice"] = json!({
            "id": note["id"],
            "status": status,
            "number": note["number"],
            "series": note["series"],
            "access_key": note["access_key"],
            "environment": issue["environment"],
            "answer": if answer.is_null() { Value::Null } else {
                json!({ "code": answer["code"], "message": answer["message"] })
            },
        });
        done["message"] = json!(outcome_message(operation_id, status, &note, &answer));
    }

    async fn current(
        &self,
        identity: &Identity,
        tool: &WriteTool,
        id: Uuid,
        body: &Value,
        employees: &Employees,
    ) -> Result<(Value, Vec<String>, Value), ToolFailure> {
        if employees.mentioned_in(&Map::from_iter([("id".into(), id.to_string().into())])) {
            return Err(ToolFailure::new(privacy::UNAVAILABLE));
        }
        let mut current = self
            .state
            .api
            .get(identity, &format!("{}/{id}", tool.resource), &[])
            .await?
            .json()?;
        if employees.mentioned_in(&Map::from_iter([(
            "partner_id".into(),
            current["data"]["partner_id"].clone(),
        )])) {
            return Err(ToolFailure::new(privacy::UNAVAILABLE));
        }
        let get = if tool.resource == "/partners" {
            "party_partner_get"
        } else {
            "finance_title_get"
        };
        let removed = employees.removed_fields(&current["data"]);
        privacy::apply(get, &mut current, employees).map_err(ToolFailure::new)?;
        let current = current["data"].take();
        let mut body = body.clone();
        if tool.resource == "/titles" {
            if current["origin"] != "manual" {
                return Err(ToolFailure::new(ONLY_MANUAL));
            }
            if body.get("version").is_none_or(Value::is_null) {
                body["version"] = current["version"].clone();
            }
        }
        Ok((current, removed, body))
    }

    /// ADR 0031 D4: the one write of a stock batch, answered per movement.
    async fn apply_stock(
        &self,
        identity: &Identity,
        confirmation: &str,
        batch: &str,
        item: &Value,
        employees: &Employees,
    ) -> Result<Value, ToolFailure> {
        let count = item["body"]["movements"].as_array().map_or(0, Vec::len);
        if count == 0
            || !self
                .state
                .catalog
                .write_route("POST", crate::stock::BATCH_PATH, &identity.scope)
        {
            return Err(ToolFailure::new(
                "O lote mudou depois da prévia. Gere uma nova prévia.",
            ));
        }
        let previewed = item
            .get("summary")
            .filter(|lines| lines.is_array())
            .cloned();
        let answer = |results: Vec<Value>| {
            let mut answer = json!({ "items": results });
            if let Some(previewed) = &previewed {
                answer["previewed"] = json!([previewed]);
            }
            answer
        };
        if self.state.work.stopping.is_cancelled() {
            return Ok(answer(crate::stock::every(count, &restarting())));
        }
        let permits = u32::try_from(count).unwrap_or(u32::MAX);
        if !self
            .state
            .writes
            .allow_n(identity.user_id, identity.company_id, permits)
        {
            return Ok(answer(crate::stock::every(count, &limited(HOUR))));
        }
        let unconfirmed = || {
            crate::stock::every(
                count,
                &json!({ "status": "unconfirmed", "message": UNCONFIRMED }),
            )
        };
        let header = format!("{confirmation}; item=0; batch={batch}");
        let response = match self
            .state
            .api
            .write(
                identity,
                Method::POST,
                crate::stock::BATCH_PATH,
                &item["body"],
                &header,
                write_timeout(&Method::POST, crate::stock::BATCH_PATH),
            )
            .await
        {
            Ok(response) => response,
            Err(_) => return Ok(answer(unconfirmed())),
        };
        let status = response.status;
        if status.is_success() {
            let Some(mut body) = written(&response) else {
                return Ok(answer(unconfirmed()));
            };
            if body["data"].is_null() {
                return Ok(answer(crate::stock::every(
                    count,
                    &json!({ "status": "done", "data": null, "message": ALREADY_WRITTEN }),
                )));
            }
            let data = match privacy::apply("", &mut body, employees) {
                Ok(()) => body["data"].take(),
                Err(_) => Value::Null,
            };
            return Ok(answer(
                (0..count)
                    .map(|index| json!({ "index": index, "status": "done", "data": data[index] }))
                    .collect(),
            ));
        }
        let error: Value = serde_json::from_slice(&response.body).unwrap_or_default();
        let (code, message) = refusal(&response);
        let results = match (status, code.as_deref()) {
            (StatusCode::UNAUTHORIZED, _) => {
                return Err(ToolFailure::new(
                    "A conexão do assistente não vale mais. Conecte o assistente de novo.",
                ));
            }
            (StatusCode::TOO_MANY_REQUESTS, _) => {
                crate::stock::every(count, &limited(response.retry_after))
            }
            (_, Some(code)) if STOPPING.contains(&code) => {
                return Err(ToolFailure {
                    status: Some(status),
                    message,
                    fixed: false,
                });
            }
            (_, Some("confirmation_unconfirmed" | "confirmation_running" | UNKNOWN)) => {
                unconfirmed()
            }
            (status, _) if status.is_server_error() => unconfirmed(),
            (StatusCode::CONFLICT, Some(crate::stock::CONTENTION_CODE)) => crate::stock::every(
                count,
                &json!({
                    "status": "failed",
                    "code": crate::stock::CONTENTION_CODE,
                    "message": crate::stock::CONTENTION,
                }),
            ),
            (_, code) => {
                let failed = error["error"]["index"]
                    .as_u64()
                    .and_then(|index| usize::try_from(index).ok())
                    .filter(|index| *index < count);
                crate::stock::refused(count, failed, code, &message)
            }
        };
        Ok(answer(results))
    }

    pub async fn apply_confirmed(
        &self,
        identity: &Identity,
        arguments: &Map<String, Value>,
    ) -> Result<Value, ToolFailure> {
        let confirmation = arguments
            .get("confirmation")
            .and_then(Value::as_str)
            .filter(|token| token.starts_with("scc_") && !token.contains([';', '\r', '\n']))
            .ok_or_else(|| ToolFailure::new("Informe a confirmação da prévia."))?;
        let items = items_of(arguments)?;
        let batch = batch_sha256(items);
        let route = |item: &Value| {
            let path = item["path"].as_str().unwrap_or_default();
            let path = path.split_once('?').map_or(path, |(path, _)| path);
            (
                item["method"].as_str().unwrap_or_default().to_uppercase(),
                path.to_owned(),
            )
        };
        if items.iter().any(|item| {
            let (method, path) = route(item);
            method == "POST" && path == crate::stock::MOVEMENT_PATH
                || (path == crate::stock::BATCH_PATH && items.len() > 1)
        }) {
            return Err(ToolFailure::new(
                "O lote mudou depois da prévia. Gere uma nova prévia.",
            ));
        }
        let employees = self.employees(identity).await?;
        if let [item] = items.as_slice()
            && route(item) == ("POST".to_owned(), crate::stock::BATCH_PATH.to_owned())
        {
            let mut answer = self
                .apply_stock(identity, confirmation, &batch, item, &employees)
                .await?;
            employees.mask(&mut answer["items"]);
            return Ok(answer);
        }
        let mut results = Vec::with_capacity(items.len());
        let mut stopped: Option<Value> = None;
        let mut unknown = false;
        let titles = crate::corrections::titles_of(items).ok_or_else(|| {
            ToolFailure::new("O lote mudou depois da prévia. Gere uma nova prévia.")
        })?;
        for (index, item) in items.iter().enumerate() {
            if unknown {
                let (method, path) = route(item);
                let invoice = method
                    .parse()
                    .ok()
                    .and_then(|method| invoice_write(&method, &path));
                results.push(unconfirmed_item(index, invoice, &path, &item["body"]));
                continue;
            }
            if let Some(rest) = &stopped {
                results.push(indexed(index, rest));
                continue;
            }
            // A correction of a title whose earlier item was not applied would
            // go without the title's version, over a title the preview did not see.
            if let Some(title) = titles[index]
                && let Some(earlier) = (0..index).find(|earlier| {
                    titles[*earlier] == Some(title) && results[*earlier]["status"] != "done"
                })
            {
                let stopped = if results[earlier]["code"] == EXPIRED {
                    results[earlier].clone()
                } else {
                    json!({ "status": "pending", "message": crate::corrections::STOPPED_TITLE })
                };
                results.push(indexed(index, &stopped));
                continue;
            }
            let method = item["method"]
                .as_str()
                .and_then(|method| Method::from_bytes(method.to_uppercase().as_bytes()).ok());
            let path = item["path"].as_str();
            let (Some(method), Some(path)) = (method, path) else {
                return Err(ToolFailure::new(
                    "O lote mudou depois da prévia. Gere uma nova prévia.",
                ));
            };
            if !self
                .state
                .catalog
                .write_route(method.as_str(), path, &identity.scope)
            {
                return Err(ToolFailure::new(
                    "O lote mudou depois da prévia. Gere uma nova prévia.",
                ));
            }
            if self.state.work.stopping.is_cancelled() {
                results.push(indexed(index, &restarting()));
                stopped = Some(restarting());
                continue;
            }
            if !self
                .state
                .writes
                .allow(identity.user_id, identity.company_id)
            {
                results.push(indexed(index, &limited(HOUR)));
                stopped = Some(limited(HOUR));
                continue;
            }
            let header = format!("{confirmation}; item={index}; batch={batch}");
            let invoice = invoice_write(&method, path);
            let purchase = purchase_write(&method, path);
            let reverse = reverse_write(&method, path);
            let timeout = write_timeout(&method, path);
            let unconfirmed = || unconfirmed_item(index, invoice, path, &item["body"]);
            let response = match self
                .state
                .api
                .write(identity, method, path, &item["body"], &header, timeout)
                .await
            {
                Ok(response) => response,
                Err(_) => {
                    results.push(unconfirmed());
                    continue;
                }
            };
            let status = response.status;
            if status.is_success() {
                let Some(mut body) = written(&response) else {
                    results.push(unconfirmed());
                    continue;
                };
                let data = match privacy::apply("", &mut body, &employees) {
                    Ok(()) => body["data"].take(),
                    Err(_) => Value::Null,
                };
                let mut done = json!({ "index": index, "status": "done", "data": data });
                if crate::attach::linked_document(path).is_some() {
                    done["message"] = json!(crate::attach::linked_message(&item["body"]));
                }
                if let Some(operation_id) = invoice {
                    self.invoice_outcome(identity, &employees, operation_id, &mut done)
                        .await;
                }
                results.push(done);
                continue;
            }
            let (code, message) = refusal(&response);
            let url = response.error_field("url");
            match (status, code.as_deref()) {
                (StatusCode::UNAUTHORIZED, _) => {
                    return Err(ToolFailure::new(
                        "A conexão do assistente não vale mais. Conecte o assistente de novo.",
                    ));
                }
                (StatusCode::TOO_MANY_REQUESTS, _) => {
                    let rest = limited(response.retry_after);
                    results.push(indexed(index, &rest));
                    stopped = Some(rest);
                }
                (_, Some("confirmation_used")) if invoice.is_some() => {
                    results.push(unconfirmed());
                }
                (_, Some(EXPIRED)) => {
                    results.push(json!({ "index": index, "status": "failed", "code": EXPIRED, "message": message }));
                }
                (_, Some(UNKNOWN)) => {
                    results.push(unconfirmed());
                    unknown = true;
                }
                (_, Some(code)) if STOPPING.contains(&code) => {
                    if index == 0 {
                        return Err(ToolFailure {
                            status: Some(status),
                            message,
                            fixed: false,
                        });
                    }
                    results.push(json!({ "index": index, "status": "failed", "code": code, "message": message }));
                    stopped = Some(json!({ "status": "pending", "message": message }));
                }
                (_, Some("confirmation_unconfirmed" | "confirmation_running")) => {
                    results.push(unconfirmed());
                }
                (_, Some("confirmation_awaiting_approval")) => {
                    results.push(json!({
                        "index": index, "status": "waiting", "message": message, "url": url,
                    }));
                }
                (_, Some("cancel_rejected")) if invoice == Some(enrichers::INVOICE_CANCEL) => {
                    results.push(json!({
                        "index": index, "status": "failed", "code": "cancel_rejected",
                        "message": format!("A SEFAZ não aceitou o cancelamento: {message}. A nota continua autorizada."),
                    }));
                }
                (status, _) if status.is_server_error() => {
                    results.push(unconfirmed());
                }
                (_, Some(code)) if purchase && code == enrichers::NEGATIVE_UNCONFIRMED => {
                    results.push(json!({
                        "index": index, "status": "failed", "code": code, "message": message,
                        "hint": enrichers::NEW_PREVIEW,
                    }));
                }
                (_, Some(code)) if reverse && code == enrichers::NEGATIVE_UNCONFIRMED => {
                    results.push(json!({
                        "index": index, "status": "failed", "code": code, "message": message,
                        "hint": enrichers::REVERSE_ON_SCREEN,
                    }));
                }
                (_, code) => {
                    results.push(json!({ "index": index, "status": "failed", "code": code, "message": message }));
                }
            }
        }
        if results.iter().all(|result| result["code"] == EXPIRED)
            && let Some(message) = results.first().and_then(|first| first["message"].as_str())
        {
            return Err(ToolFailure {
                status: Some(StatusCode::CONFLICT),
                message: message.to_owned(),
                fixed: false,
            });
        }
        let previewed: Vec<Value> = items
            .iter()
            .filter_map(|item| {
                item.get("summary")
                    .filter(|lines| lines.is_array())
                    .cloned()
            })
            .collect();
        results.iter_mut().for_each(|result| employees.mask(result));
        let outcome = crate::corrections::outcome(items, &results);
        let mut answer = json!({ "items": results });
        if let Some(outcome) = outcome {
            answer["outcome"] = json!(outcome);
        }
        if !previewed.is_empty() {
            answer["previewed"] = Value::Array(previewed);
        }
        Ok(answer)
    }
}

const ALREADY_WRITTEN: &str = "Já gravado.";
pub const RESTARTING: &str = "O assistente está reiniciando. Em instantes, envie de novo o lote inteiro, sem mudar nada, com a mesma confirmação, mesmo que ela tenha expirado. O que já foi gravado não se repete. Gere uma nova prévia só dos itens que responderem que a confirmação expirou.";
const LIMITED: &str = "Muitas solicitações do assistente. Espere {tempo} e envie de novo o lote inteiro, sem mudar nada, com a mesma confirmação, mesmo que ela tenha expirado. O que já foi gravado não se repete. Gere uma nova prévia só dos itens que responderem que a confirmação expirou.";
const RESEND: &str = "envie de novo o lote inteiro";
const SENT_BEFORE: &str = "Se este item já tinha sido enviado, confira na tela.";
const NOTE_UNREAD: &str = "A nota foi enviada. Consulte a nota para ver a resposta da SEFAZ.";
const CANCEL_UNREAD: &str =
    "O cancelamento foi enviado. Consulte a nota para ver a resposta da SEFAZ.";
const NOTE_UNCONFIRMED: &str = "Não foi possível confirmar o resultado com a SEFAZ. A nota pode ter sido enviada. Consulte as notas da venda antes de gerar outra prévia.";
const CANCEL_UNCONFIRMED: &str = "Não foi possível confirmar o cancelamento. Ele pode ter sido enviado. Consulte a nota antes de tentar de novo.";

fn indexed(index: usize, item: &Value) -> Value {
    let mut item = item.clone();
    item["index"] = json!(index);
    item
}

/// What a limit stopped may have been written by an earlier send.
fn limited(retry_after: Option<u64>) -> Value {
    let message = LIMITED.replace("{tempo}", &wait(retry_after));
    json!({ "status": "unconfirmed", "message": message })
}

fn wait(seconds: Option<u64>) -> String {
    match seconds.map(|seconds| seconds.div_ceil(60)) {
        None | Some(0) => "alguns minutos".to_owned(),
        Some(1) => "1 minuto".to_owned(),
        Some(minutes @ 2..=59) => format!("{minutes} minutos"),
        Some(minutes) => match minutes.div_ceil(60) {
            1 => "1 hora".to_owned(),
            hours => format!("{hours} horas"),
        },
    }
}

/// Whether an item's own message already says to send the whole batch again.
pub fn asks_to_resend(result: &Value) -> bool {
    result["message"]
        .as_str()
        .is_some_and(|message| message.contains(RESEND))
}

/// What the stop held back may have been written by an earlier send.
fn restarting() -> Value {
    json!({ "status": "unconfirmed", "message": RESTARTING })
}

/// The body of a 2xx: `Null` when it came empty, `None` when it can't be read.
fn written(response: &ApiResponse) -> Option<Value> {
    if response.body.trim_ascii().is_empty() {
        return Some(Value::Null);
    }
    serde_json::from_slice(&response.body).ok()
}

fn refusal(response: &ApiResponse) -> (Option<String>, String) {
    let (code, message) = response.error();
    let message = match message {
        Some(message) if response.status == StatusCode::FORBIDDEN => {
            format!("{message} {SENT_BEFORE}")
        }
        Some(message) => message,
        None => UNCONFIRMED.to_owned(),
    };
    (code, message)
}

/// `POST /purchases` or `PATCH /purchases/{id}`: the purchase writes, whose
/// `negative_balance_unconfirmed` gets the apply hint (AC-3b).
fn purchase_write(method: &Method, path: &str) -> bool {
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    match *method {
        Method::POST => path == "/purchases",
        Method::PATCH => path
            .strip_prefix("/purchases/")
            .is_some_and(|id| Uuid::parse_str(id).is_ok()),
        _ => false,
    }
}

/// ADR 0032 D6: `POST /movements/{id}/reverse`.
fn reverse_write(method: &Method, path: &str) -> bool {
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    *method == Method::POST
        && path
            .strip_prefix("/movements/")
            .and_then(|rest| rest.strip_suffix("/reverse"))
            .is_some_and(|id| Uuid::parse_str(id).is_ok())
}

fn invoice_write(method: &Method, path: &str) -> Option<&'static str> {
    if method != Method::POST {
        return None;
    }
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    if path == "/invoices/issue" {
        return Some(enrichers::INVOICE_ISSUE);
    }
    let rest = path.strip_prefix("/invoices/")?;
    let (id, action) = rest.split_once('/')?;
    Uuid::parse_str(id).ok()?;
    match action {
        "retry" => Some(enrichers::INVOICE_RETRY),
        "cancel" => Some(enrichers::INVOICE_CANCEL),
        _ => None,
    }
}

pub fn write_timeout(method: &Method, path: &str) -> std::time::Duration {
    if invoice_write(method, path).is_some() {
        SEFAZ_TIMEOUT
    } else {
        TIMEOUT
    }
}

fn unconfirmed_item(index: usize, invoice: Option<&str>, path: &str, body: &Value) -> Value {
    let mut item = json!({ "index": index, "status": "unconfirmed", "message": UNCONFIRMED });
    if let Some(document) = crate::attach::linked_document(path) {
        item["message"] = json!(crate::attach::LINK_UNCONFIRMED);
        item["check"] = json!({
            "operation_id": "finance_document_get",
            "path": { "id": document },
        });
        return item;
    }
    let check = match invoice {
        Some(enrichers::INVOICE_ISSUE) => json!({
            "operation_id": "fiscal_invoice_list",
            "query": { "operation": "sale", "operation_id": body["sale_id"] },
        }),
        Some(enrichers::INVOICE_RETRY | enrichers::INVOICE_CANCEL) => json!({
            "operation_id": "fiscal_invoice_get",
            "path": {
                "id": path.trim_start_matches("/invoices/").split('/').next().unwrap_or_default(),
            },
        }),
        _ => return item,
    };
    item["message"] = json!(if invoice == Some(enrichers::INVOICE_CANCEL) {
        CANCEL_UNCONFIRMED
    } else {
        NOTE_UNCONFIRMED
    });
    item["check"] = check;
    item
}

fn outcome_message(operation_id: &str, status: &str, note: &Value, answer: &Value) -> String {
    let said = format!(
        "{} · {}",
        answer["code"].as_str().unwrap_or("?"),
        answer["message"].as_str().unwrap_or("?")
    );
    let number = note["number"].as_str().unwrap_or("?");
    let series = note["series"].as_str().unwrap_or("?");
    match (operation_id, status) {
        (enrichers::INVOICE_CANCEL, "canceled") => {
            format!("Nota {series}-{number} cancelada na SEFAZ.")
        }
        (enrichers::INVOICE_CANCEL, _) => format!(
            "A SEFAZ não aceitou o cancelamento: {said}. A nota continua autorizada."
        ),
        (_, "authorized") => {
            let authorized = format!(
                "Nota autorizada pela SEFAZ. Nota {series}-{number}, chave de acesso {}.",
                note["access_key"].as_str().unwrap_or("?")
            );
            if note["issue"]["environment"] == "homologation" {
                format!("{authorized} Ambiente de homologação: nota de teste, sem valor fiscal.")
            } else {
                authorized
            }
        }
        (_, "processing") => "Nota enviada. A SEFAZ ainda não respondeu; o sistema confere sozinho a cada 5 minutos. Consulte a nota em instantes.".to_owned(),
        (_, "rejected") => format!(
            "A SEFAZ rejeitou a nota: {said}. O número {number} continua reservado. Corrija o que a SEFAZ apontou e peça para reenviar a nota rejeitada."
        ),
        (_, "denied") => format!(
            "A SEFAZ denegou a nota: {said}. Esta nota não pode ser enviada de novo. Fale com o seu contador."
        ),
        _ => NOTE_UNREAD.to_owned(),
    }
}

fn shown_value(key: &str, current: &Value) -> Value {
    match (key, current) {
        ("installments", Value::Array(installments)) => Value::Array(
            installments
                .iter()
                .map(|installment| {
                    json!({ "due_on": installment["due_on"], "amount": installment["amount"] })
                })
                .collect(),
        ),
        _ => current.clone(),
    }
}

#[cfg(test)]
pub(crate) mod tests_support {
    use serde_json::Value;

    pub fn unconfirmed(index: usize, invoice: Option<&str>, path: &str, body: &Value) -> Value {
        super::unconfirmed_item(index, invoice, path, body)
    }
}

#[cfg(test)]
mod purchase_write_tests {
    use reqwest::Method;

    use super::purchase_write;

    #[test]
    fn only_a_purchase_register_or_update_is_a_purchase_write() {
        let id = "0190a8a8-7b1c-7c3e-8f00-000000000073";
        assert!(purchase_write(&Method::POST, "/purchases"));
        assert!(purchase_write(&Method::PATCH, &format!("/purchases/{id}")));
        assert!(purchase_write(
            &Method::PATCH,
            &format!("/purchases/{id}?version=2")
        ));
        assert!(!purchase_write(&Method::PATCH, "/purchases/x"));
        assert!(!purchase_write(&Method::POST, &format!("/purchases/{id}")));
        assert!(!purchase_write(&Method::POST, "/movements"));
        assert!(!purchase_write(&Method::PATCH, &format!("/titles/{id}")));
        assert!(!purchase_write(&Method::POST, "/purchase-requests"));
    }
}
