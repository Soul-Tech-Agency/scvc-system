use std::collections::HashMap;

use reqwest::StatusCode;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::api::{Identity, ToolFailure};
use crate::catalog::{Catalog, Operation};
use crate::corrections::{self, Batch};
use crate::enrichers;
use crate::operations::{Class, Delete};
use crate::privacy::{self, Employees};
use crate::tools::{Assistant, SEARCH_PAGE};
use crate::writes::{NO_EMPLOYEES, ONLY_MANUAL, is_employee_type, items_of};

/// Record names by path, read at most once within one preview (Peneira N-2).
type Names = HashMap<String, Option<String>>;

const HARD_DELETE: &str =
    "O assistente não apaga nada de forma definitiva. Para excluir de vez, faça pelo sistema.";
const NOT_YET: &str =
    "Esta operação ainda não está disponível para o assistente. Faça pelo sistema.";
const UNKNOWN: &str = "Operação não disponível para o assistente.";
const ALONE: &str = "Operações sensíveis vão sozinhas na confirmação. Envie uma por vez.";
const SAME_REQUEST: &str =
    "Um pedido de compra por vez neste lote. Separe as mudanças do mesmo pedido.";
const SOFT_REMOVED: &str = "fica registrado, e só alguns registros, como contratos e contas bancárias, podem voltar para as telas";
const PHYSICAL_REMOVED: &str = "Este registro não poderá ser recuperado.";
/// The most pages of a list read to find the record a write starts from.
const RECORD_PAGES: usize = 10;

fn matches_type(kind: &str, value: &Value) -> bool {
    match kind {
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "null" => value.is_null(),
        _ => true,
    }
}

const ECHOED_NAME_CHARS: usize = 120;

fn echoed(name: &str) -> String {
    match name.char_indices().nth(ECHOED_NAME_CHARS) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name.to_owned(),
    }
}

fn is_object_schema(schema: &Value) -> bool {
    schema["properties"].is_object()
        || schema["type"] == "object"
        || schema["type"]
            .as_array()
            .is_some_and(|kinds| kinds.iter().any(|kind| kind == "object"))
}

pub fn validate(schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    if value.is_null() && schema["nullable"] == true {
        return Ok(());
    }
    for key in ["anyOf", "oneOf"] {
        if let Some(options) = schema[key].as_array() {
            return match options
                .iter()
                .map(|option| validate(option, value, at))
                .find(Result::is_ok)
            {
                Some(ok) => ok,
                None => match options
                    .iter()
                    .filter(|option| is_object_schema(option))
                    .collect::<Vec<_>>()
                    .as_slice()
                {
                    [object] if value.is_object() => validate(object, value, at),
                    _ => Err(format!("{at}: valor inválido.")),
                },
            };
        }
    }
    if let Some(parts) = schema["allOf"].as_array() {
        parts
            .iter()
            .try_for_each(|part| validate(part, value, at))?;
    }
    let kinds: Vec<&str> = match &schema["type"] {
        Value::String(kind) => vec![kind],
        Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if !kinds.is_empty() && !kinds.iter().any(|kind| matches_type(kind, value)) {
        return Err(format!(
            "{at}: tipo inválido, esperado {}.",
            kinds.join(" ou ")
        ));
    }
    if let Some(options) = schema["enum"].as_array()
        && !options.contains(value)
    {
        return Err(format!("{at}: valor fora das opções permitidas."));
    }
    if let Some(number) = value.as_i64()
        && (schema["minimum"].as_i64().is_some_and(|min| number < min)
            || schema["maximum"].as_i64().is_some_and(|max| number > max))
    {
        return Err(format!("{at}: valor fora do limite."));
    }
    match value {
        Value::Object(fields) => {
            let properties = schema["properties"].as_object();
            for name in schema["required"].as_array().into_iter().flatten() {
                let name = name.as_str().unwrap_or_default();
                if !fields.contains_key(name) {
                    return Err(format!("{at}: falta {name}."));
                }
            }
            for (name, field) in fields {
                match (
                    properties.and_then(|properties| properties.get(name)),
                    &schema["additionalProperties"],
                ) {
                    (Some(property), _) => validate(property, field, &format!("{at}.{name}"))?,
                    (None, Value::Bool(true)) => {}
                    (None, extra @ Value::Object(_)) => {
                        validate(extra, field, &format!("{at}.{}", echoed(name)))?;
                    }
                    (None, additional) if *additional == false || properties.is_some() => {
                        return Err(format!("{at}: campo desconhecido {}.", echoed(name)));
                    }
                    (None, _) => {}
                }
            }
        }
        Value::Array(items) => {
            if let Some(item_schema) = schema.get("items") {
                for (index, item) in items.iter().enumerate() {
                    validate(item_schema, item, &format!("{at}[{index}]"))?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn args<'a>(
    item: &'a Value,
    name: &str,
    empty: &'a Map<String, Value>,
) -> Result<&'a Map<String, Value>, String> {
    match item.get(name) {
        None | Some(Value::Null) => Ok(empty),
        Some(Value::Object(map)) => Ok(map),
        Some(_) => Err(format!("{name} deve ser um objeto.")),
    }
}

fn read_templates(operation: &Operation) -> Vec<String> {
    let mut templates = Vec::new();
    if operation.method != "post" || operation.path.contains('{') {
        templates.push(operation.path.clone());
    }
    if let Some((parent, last)) = operation.path.rsplit_once('/')
        && !parent.is_empty()
        && !last.starts_with('{')
    {
        templates.push(parent.to_owned());
    }
    if operation.id.starts_with("weighing_ticket_scale_removal_") {
        templates.push("/tickets/{id}".to_owned());
    }
    templates
}

fn takes_version(schema: &Value) -> bool {
    schema["properties"].get("version").is_some()
        || schema["oneOf"]
            .as_array()
            .is_some_and(|options| options.iter().any(takes_version))
}

fn repeats_a_request(prepared: &[Prepared<'_>]) -> bool {
    let mut only_quotes = HashMap::new();
    prepared
        .iter()
        .filter(|item| item.operation.path.starts_with("/purchase-requests/{id}"))
        .filter_map(|item| {
            let id = Uuid::parse_str(item.path_args.get("id")?.as_str()?).ok()?;
            let adds_a_quote = item.operation.id == "procurement_quote_register"
                && item.body.get("version").is_none_or(Value::is_null);
            Some((id, adds_a_quote))
        })
        .any(|(id, adds_a_quote)| {
            only_quotes
                .insert(id, adds_a_quote)
                .is_some_and(|before| !(before && adds_a_quote))
        })
}

/// The member's own name, the only change without a record to read first.
const OWN_NAME: &str = "party_user_update";

fn changes(operation: &Operation) -> bool {
    matches!(operation.method.as_str(), "patch" | "put")
}

/// Where the record a write starts from is read: by itself, as an item of its parent's `key` or,
/// when the parent doesn't have it, of the `list` under it, or in its collection's list, found by
/// the id in the path's `param`.
enum CurrentRead<'a> {
    Record(&'a Operation),
    ItemOf {
        read: &'a Operation,
        list: Option<&'a Operation>,
        key: &'a str,
        param: &'a str,
    },
    Listed {
        read: &'a Operation,
        param: &'a str,
    },
}

fn current_read<'a>(
    catalog: &'a Catalog,
    operation: &'a Operation,
    scope: &str,
) -> Option<CurrentRead<'a>> {
    if let Some(read) = read_templates(operation)
        .iter()
        .find_map(|template| catalog.read_at(template, scope))
    {
        return Some(CurrentRead::Record(read));
    }
    let (rest, last) = operation.path.rsplit_once('/')?;
    let param = last.strip_prefix('{')?.strip_suffix('}')?;
    if let Some((parent, key)) = rest.rsplit_once('/')
        && parent.ends_with('}')
    {
        let read = catalog.read_at(parent, scope)?;
        return Some(CurrentRead::ItemOf {
            read,
            list: catalog.read_at(rest, scope),
            key,
            param,
        });
    }
    let read = catalog.read_at(rest, scope)?;
    Some(CurrentRead::Listed { read, param })
}

/// The item the path's `param` names: by its own field of that name or, without one, by its `id`.
fn item_with(items: &Value, param: &str, id: &Value) -> Option<Value> {
    items
        .as_array()?
        .iter()
        .find(|item| item.get(param).unwrap_or(&item["id"]) == id)
        .cloned()
}

/// The record a write starts from: what the assistant may see of it, and its fields the employee
/// filter removed.
struct Before {
    record: Value,
    removed: Vec<String>,
}

struct Prepared<'a> {
    operation: &'a Operation,
    path_args: Map<String, Value>,
    path: String,
    query: Vec<(String, String)>,
    body: Value,
}

const SUMMARY_LINES: usize = 40;
const SUMMARY_BYTES: usize = 8 * 1024;
const SUMMARY_LINE_CHARS: usize = 1000;
const SUMMARY_HEAD: usize = 4;
const SUMMARY_TAIL: usize = 15;

fn clipped(line: &str) -> String {
    match line.char_indices().nth(SUMMARY_LINE_CHARS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}

fn omitted(count: usize) -> String {
    format!("({count} linhas omitidas)")
}

fn rendered(lines: &[String], keep: &[bool]) -> Vec<String> {
    let mut out = Vec::new();
    let mut gap = 0;
    for (line, kept) in lines.iter().zip(keep) {
        if *kept {
            if gap > 0 {
                out.push(omitted(gap));
                gap = 0;
            }
            out.push(line.clone());
        } else {
            gap += 1;
        }
    }
    if gap > 0 {
        out.push(omitted(gap));
    }
    out
}

fn fits(lines: &[String]) -> bool {
    lines.len() <= SUMMARY_LINES && lines.iter().map(String::len).sum::<usize>() <= SUMMARY_BYTES
}

/// The lines the member approves, within the API's 40 lines and 8 KiB per
/// item. When they don't fit, middle lines (items, installments) go, each
/// run replaced by "(N linhas omitidas)". The first lines (operation,
/// recipient, environment, production), the pinned line (the note's total,
/// marked by its position, never by its text) and the last line (the SEFAZ
/// line, or `NOTE_MASKED` after it) always stay; then up to 15 last lines, then
/// the others in order, while they fit. `None` when even those don't fit.
pub(crate) fn fit_summary(lines: Vec<String>, pinned: Option<usize>) -> Option<Vec<String>> {
    let lines: Vec<String> = lines.iter().map(|line| clipped(line)).collect();
    if fits(&lines) {
        return Some(lines);
    }
    let total = lines.len();
    let head = SUMMARY_HEAD.min(total);
    let base = |tail: usize| -> Vec<bool> {
        (0..total)
            .map(|index| index < head || index >= total - tail || Some(index) == pinned)
            .collect()
    };
    let mut tail = SUMMARY_TAIL.min(total - head);
    while tail > 1 && !fits(&rendered(&lines, &base(tail))) {
        tail -= 1;
    }
    let mut keep = base(tail);
    if !fits(&rendered(&lines, &keep)) {
        return None;
    }
    for index in 0..total {
        if keep[index] {
            continue;
        }
        keep[index] = true;
        if !fits(&rendered(&lines, &keep)) {
            keep[index] = false;
        }
    }
    Some(rendered(&lines, &keep))
}

const SUMMARY_TOO_LONG: &str =
    "A prévia é longa demais para a aprovação na tela. Faça esta operação pela tela.";

fn summary_of(entry: &Value, pinned: Option<usize>) -> Option<Vec<Value>> {
    let lines: Vec<String> = std::iter::once(entry["label"].clone())
        .chain(entry["lines"].as_array().into_iter().flatten().cloned())
        .filter_map(|line| line.as_str().map(str::to_owned))
        .collect();
    Some(
        fit_summary(lines, pinned)?
            .into_iter()
            .map(Value::String)
            .collect(),
    )
}

pub(crate) fn with_query(path: &str, query: &[(String, String)]) -> String {
    if query.is_empty() {
        return path.to_owned();
    }
    match reqwest::Url::parse_with_params("http://localhost/", query) {
        Ok(url) => format!("{path}?{}", url.query().unwrap_or_default()),
        Err(_) => path.to_owned(),
    }
}

impl Assistant {
    fn write_operation(&self, identity: &Identity, id: &str) -> Result<&Operation, &'static str> {
        let catalog = &self.state.catalog;
        if privacy::is_employee_operation(id) && catalog.class_of(id) != Some(Class::Purge) {
            return Err(privacy::EMPLOYEE_DATA);
        }
        match catalog.get(id) {
            Some(operation)
                if operation.is_write() && operation.class.reached_by(&identity.scope) =>
            {
                if operation.class == Class::WriteS && !enrichers::has(id) {
                    return Err(NOT_YET);
                }
                Ok(operation)
            }
            _ if catalog.class_of(id) == Some(Class::Purge) => Err(HARD_DELETE),
            _ => Err(UNKNOWN),
        }
    }

    fn prepare<'a>(
        &'a self,
        identity: &Identity,
        item: &Value,
        employees: &Employees,
    ) -> Result<Prepared<'a>, String> {
        let id = item["operation_id"]
            .as_str()
            .ok_or("informe operation_id.")?;
        let operation = self.write_operation(identity, id)?;
        let empty = Map::new();
        let path_args = args(item, "path_params", &empty)?;
        let query_args = args(item, "query", &empty)?;
        if privacy::any_mark([path_args, query_args], item.get("body")) {
            return Err(privacy::MARKED.to_owned());
        }
        let (path, query) = operation.build_request(path_args, query_args)?;
        let body = match &operation.body {
            Some(schema) => {
                let body = item.get("body").cloned().unwrap_or_else(|| json!({}));
                validate(schema, &body, "body")?;
                body
            }
            None => {
                if item
                    .get("body")
                    .is_some_and(|body| !body.is_null() && body != &json!({}))
                {
                    return Err("esta operação não recebe body.".to_owned());
                }
                Value::Null
            }
        };
        if is_employee_type(&body) {
            return Err(NO_EMPLOYEES.to_owned());
        }
        let partner = body["partner_id"]
            .as_str()
            .map(|id| Map::from_iter([("id".to_owned(), Value::String(id.to_owned()))]));
        if employees.mentioned_in(path_args)
            || partner.is_some_and(|partner| employees.mentioned_in(&partner))
            || employees.referenced_in(&body)
            || employees.payroll_write(&path, path_args, &body)
        {
            return Err(privacy::UNAVAILABLE.to_owned());
        }
        Ok(Prepared {
            operation,
            path_args: path_args.clone(),
            path,
            query,
            body,
        })
    }

    async fn fetch(
        &self,
        identity: &Identity,
        employees: &Employees,
        read: &Operation,
        path_args: &Map<String, Value>,
        query_args: &Map<String, Value>,
    ) -> Result<Option<(Value, Value)>, ToolFailure> {
        let args: Map<String, Value> = path_args
            .iter()
            .filter(|(name, _)| {
                read.params
                    .iter()
                    .any(|param| param.location == "path" && &param.name == *name)
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        let Ok((path, query)) = read.build_request(&args, query_args) else {
            return Ok(None);
        };
        let response = self.state.api.get(identity, &path, &query).await?;
        let status = response.status;
        if !status.is_success() {
            let (_, message) = response.error();
            return Err(ToolFailure {
                status: Some(status),
                message: message.unwrap_or_else(|| privacy::UNAVAILABLE.to_owned()),
            });
        }
        let mut body = response.json()?;
        enrichers::refuse_removed_contract(&path, &body["data"])?;
        let read_data = body["data"].clone();
        if body["data"].is_object() && employees.referenced_in(&body["data"]) {
            return Err(ToolFailure::new(privacy::UNAVAILABLE));
        }
        if let Some(items) = body["data"].as_array_mut() {
            items.retain(|item| !employees.referenced_in(item));
        }
        if identity.scope.split(' ').any(|scope| scope == "full") {
            privacy::filter_employees(&read.id, &mut body, employees).map_err(ToolFailure::new)?;
            privacy::apply_full(&read.id, &mut body).map_err(ToolFailure::new)?;
        } else {
            privacy::apply(&read.id, &mut body, employees).map_err(ToolFailure::new)?;
        }
        Ok(Some((body["data"].take(), read_data)))
    }

    /// The item of a list the path's `param` names, read page by page until it comes.
    async fn listed(
        &self,
        identity: &Identity,
        employees: &Employees,
        list: &Operation,
        path_args: &Map<String, Value>,
        param: &str,
        id: &Value,
    ) -> Result<Option<(Value, Value)>, ToolFailure> {
        let paged = list.has_query("per_page");
        for page in 1..=RECORD_PAGES {
            let mut query = Map::new();
            if paged {
                query.insert("page".to_owned(), json!(page));
                query.insert("per_page".to_owned(), json!(SEARCH_PAGE));
            }
            let Some((items, read_items)) = self
                .fetch(identity, employees, list, path_args, &query)
                .await?
            else {
                break;
            };
            if let Some(read) = item_with(&read_items, param, id) {
                return Ok(item_with(&items, param, id).map(|item| (item, read)));
            }
            let read = read_items.as_array().map_or(0, Vec::len);
            if !paged || read < SEARCH_PAGE {
                break;
            }
        }
        Ok(None)
    }

    async fn before(
        &self,
        identity: &Identity,
        prepared: &Prepared<'_>,
        employees: &Employees,
    ) -> Result<Option<Before>, ToolFailure> {
        let operation = prepared.operation;
        let found = match current_read(&self.state.catalog, operation, &identity.scope) {
            Some(CurrentRead::Record(read)) if enrichers::goes_on_unread(&operation.id) => self
                .fetch(identity, employees, read, &prepared.path_args, &Map::new())
                .await
                .ok()
                .flatten()
                .filter(|(_, read)| !employees.named_in(read)),
            Some(CurrentRead::Record(read)) => {
                self.fetch(identity, employees, read, &prepared.path_args, &Map::new())
                    .await?
            }
            Some(CurrentRead::ItemOf {
                read,
                list,
                key,
                param,
            }) => {
                match self
                    .fetch(identity, employees, read, &prepared.path_args, &Map::new())
                    .await?
                {
                    Some((record, read_record)) => {
                        let id = &prepared.path_args[param];
                        let found = match list {
                            Some(list) if record[key].is_null() => {
                                self.listed(
                                    identity,
                                    employees,
                                    list,
                                    &prepared.path_args,
                                    param,
                                    id,
                                )
                                .await?
                            }
                            _ => item_with(&record[key], param, id).map(|child| {
                                let read = item_with(&read_record[key], param, id);
                                (child, read.unwrap_or_default())
                            }),
                        };
                        let (mut child, read_child) =
                            found.ok_or_else(|| ToolFailure::new("Registro não encontrado."))?;
                        if child.get("version").is_none_or(Value::is_null)
                            && !record["version"].is_null()
                        {
                            child["version"] = record["version"].clone();
                        }
                        Some((child, read_child))
                    }
                    None => None,
                }
            }
            Some(CurrentRead::Listed { read, param }) => self
                .listed(
                    identity,
                    employees,
                    read,
                    &Map::new(),
                    param,
                    &prepared.path_args[param],
                )
                .await
                .ok()
                .flatten(),
            None => None,
        };
        if found.is_none() && changes(operation) && operation.id != OWN_NAME {
            return Err(ToolFailure::new(privacy::UNAVAILABLE));
        }
        Ok(found.map(|(mut record, mut read)| {
            for (field, stored) in enrichers::stored_fields(&operation.id) {
                for side in [&mut record, &mut read] {
                    if let Some(value) = side.pointer(stored).cloned() {
                        side[*field] = value;
                    }
                }
            }
            Before {
                record,
                removed: employees.removed_fields(&read),
            }
        }))
    }

    /// A record's name, read once per path within one preview (Peneira N-2);
    /// `None` when it cannot be read.
    async fn memo_name(
        &self,
        identity: &Identity,
        employees: &Employees,
        names: &mut Names,
        path: String,
    ) -> Option<String> {
        if let Some(name) = names.get(&path) {
            return name.clone();
        }
        let name = self.name_of(identity, employees, &path).await.ok();
        names.insert(path, name.clone());
        name
    }

    /// The names of a balance the batch leaves below zero, as its AC-22 line;
    /// `None` when one cannot be read.
    async fn negative_balance_line(
        &self,
        identity: &Identity,
        employees: &Employees,
        names: &mut Names,
        balance: &Value,
    ) -> Option<String> {
        let partner = self
            .memo_name(
                identity,
                employees,
                names,
                format!("/partners/{}", balance["owner_id"].as_str()?),
            )
            .await?;
        let product = self
            .memo_name(
                identity,
                employees,
                names,
                format!("/products/{}", balance["product_id"].as_str()?),
            )
            .await?;
        let harvest = match balance["harvest_id"].as_str() {
            Some(harvest) => Some(
                self.memo_name(identity, employees, names, format!("/harvests/{harvest}"))
                    .await?,
            ),
            None => None,
        };
        Some(crate::stock::negative_line(
            &partner,
            &product,
            harvest.as_deref(),
            balance["current"].as_i64()?,
            balance["resulting"].as_i64()?,
            balance["unit"].as_str().unwrap_or_default(),
        ))
    }

    /// D5.1: the current → resulting line of a taking line that stays at zero
    /// or above. It is never left out (Peneira N-1): a name that cannot be read
    /// is shown as its id with the unknown-name marker, and an entry without
    /// its quantities gets the AC-24 line.
    async fn taken_line(
        &self,
        identity: &Identity,
        employees: &Employees,
        names: &mut Names,
        balance: &Value,
    ) -> String {
        let (Some(current), Some(resulting)) =
            (balance["current"].as_i64(), balance["resulting"].as_i64())
        else {
            let partner = self
                .partner_name(identity, employees, names, balance["owner_id"].as_str())
                .await;
            return crate::stock::unread_line(partner.as_deref());
        };
        let owner = match balance["owner_id"].as_str() {
            Some(owner) => Some(
                self.name_or_id(identity, employees, names, "partners", owner)
                    .await,
            ),
            None => None,
        };
        let product = self
            .name_or_id(
                identity,
                employees,
                names,
                "products",
                balance["product_id"].as_str().unwrap_or_default(),
            )
            .await;
        let harvest = match balance["harvest_id"].as_str() {
            Some(harvest) => Some(
                self.name_or_id(identity, employees, names, "harvests", harvest)
                    .await,
            ),
            None => None,
        };
        crate::stock::balance_line(
            owner.as_deref(),
            &product,
            harvest.as_deref(),
            current,
            resulting,
            balance["unit"].as_str().unwrap_or_default(),
        )
    }

    /// The record's name, or its id with the unknown-name marker (N-1).
    async fn name_or_id(
        &self,
        identity: &Identity,
        employees: &Employees,
        names: &mut Names,
        collection: &str,
        id: &str,
    ) -> String {
        self.memo_name(identity, employees, names, format!("/{collection}/{id}"))
            .await
            .unwrap_or_else(|| crate::stock::unknown_name(id))
    }

    async fn partner_name(
        &self,
        identity: &Identity,
        employees: &Employees,
        names: &mut Names,
        partner: Option<&str>,
    ) -> Option<String> {
        self.memo_name(
            identity,
            employees,
            names,
            format!("/partners/{}", partner?),
        )
        .await
    }

    /// ADR 0031 D4/D5: a preview of stock movements only. The API's
    /// validate-only route checks them as the write would; the model's flag is
    /// dropped and set only where the API says a confirmation is required; the
    /// token covers one `POST /movements/batch`.
    async fn preview_stock(
        &self,
        identity: &Identity,
        prepared: &[Prepared<'_>],
        employees: &Employees,
        full: bool,
    ) -> Result<Value, ToolFailure> {
        let mut bodies: Vec<Value> = prepared
            .iter()
            .map(|item| {
                let mut body = item.body.clone();
                if let Some(fields) = body.as_object_mut() {
                    fields.remove(enrichers::NEGATIVE_FLAG);
                }
                body
            })
            .collect();
        let mut lines: Vec<Vec<String>> = vec![Vec::new(); bodies.len()];
        let mut names = Names::new();
        let mut check: Option<(usize, Value)> = None;
        let unavailable =
            || json!({ "code": "unavailable", "message": crate::stock::UNAVAILABLE, "hint": null });
        match self
            .state
            .api
            .post(
                identity,
                crate::stock::PREVIEW_PATH,
                &json!({ "movements": bodies }),
            )
            .await
        {
            Ok(response) if response.status.is_success() => {
                let answer = response.json()?;
                let data = &answer["data"];
                if data["balance_checked"] == true {
                    for balance in data["balances"].as_array().into_iter().flatten() {
                        let Some(index) = balance["index"]
                            .as_u64()
                            .and_then(|index| usize::try_from(index).ok())
                            .filter(|index| *index < bodies.len())
                        else {
                            continue;
                        };
                        if balance["below_zero"] != false {
                            continue;
                        }
                        let line = self
                            .taken_line(identity, employees, &mut names, balance)
                            .await;
                        lines[index].push(line);
                    }
                    for balance in data["negative_balances"].as_array().into_iter().flatten() {
                        let Some(index) = balance["index"]
                            .as_u64()
                            .and_then(|index| usize::try_from(index).ok())
                            .filter(|index| *index < bodies.len())
                        else {
                            continue;
                        };
                        match self
                            .negative_balance_line(identity, employees, &mut names, balance)
                            .await
                        {
                            Some(line) => {
                                lines[index].push(line);
                                if balance["confirmation_required"] == true {
                                    bodies[index][enrichers::NEGATIVE_FLAG] = Value::Bool(true);
                                }
                            }
                            None => {
                                let partner = self
                                    .partner_name(
                                        identity,
                                        employees,
                                        &mut names,
                                        balance["owner_id"].as_str(),
                                    )
                                    .await;
                                lines[index].push(crate::stock::unread_line(partner.as_deref()));
                            }
                        }
                    }
                } else {
                    for (index, body) in bodies.iter().enumerate() {
                        if let Some(partner) = crate::stock::takes_from_partner(body) {
                            let name = self
                                .partner_name(identity, employees, &mut names, Some(partner))
                                .await;
                            lines[index].push(crate::stock::hidden_line(name.as_deref()));
                        }
                    }
                }
            }
            Ok(response) => {
                let status = response.status;
                let error: Value = serde_json::from_slice(&response.body).unwrap_or_default();
                let (code, message) = response.error();
                match status {
                    StatusCode::UNAUTHORIZED
                    | StatusCode::FORBIDDEN
                    | StatusCode::TOO_MANY_REQUESTS => {
                        response
                            .json()
                            .map_err(|failure| failure.masked(employees))?;
                    }
                    StatusCode::CONFLICT
                        if code.as_deref() == Some(crate::stock::CONTENTION_CODE) =>
                    {
                        check = Some((
                            0,
                            json!({ "code": crate::stock::CONTENTION_CODE, "message": crate::stock::CONTENTION, "hint": null }),
                        ));
                    }
                    status if status.is_client_error() => {
                        let index = error["error"]["index"]
                            .as_u64()
                            .and_then(|index| usize::try_from(index).ok())
                            .filter(|index| *index < bodies.len())
                            .unwrap_or(0);
                        let mut refused = json!({ "code": code, "message": message, "hint": null });
                        if let Some(balance) = error["error"].get("balance") {
                            refused["balance"] = balance.clone();
                        }
                        check = Some((index, refused));
                    }
                    _ => check = Some((0, unavailable())),
                }
            }
            Err(_) => check = Some((0, unavailable())),
        }
        if check.is_none()
            && bodies.iter().any(|body| {
                body["kind"] == "exit" && crate::stock::takes_from_partner(body).is_some()
            })
            && let Ok(settings) = self
                .state
                .api
                .get_json(identity, crate::stock::SETTINGS_PATH)
                .await
        {
            for index in crate::stock::shareholder_exits(&bodies, &settings["data"]) {
                lines[index].push(crate::stock::SHAREHOLDER_FEE_FREE.to_owned());
            }
        }
        if let Some(index) = crate::stock::swap_index(&bodies) {
            lines[index].push(crate::stock::SWAP.to_owned());
        }
        let operation = prepared[0].operation;
        let items: Vec<Value> = bodies
            .iter()
            .enumerate()
            .map(|(index, body)| {
                let mut entry = json!({
                    "index": index,
                    "operation_id": operation.id,
                    "label": operation.label,
                    "method": operation.method.to_uppercase(),
                    "lines": lines[index],
                    "after": body,
                });
                if let Some((at, refused)) = &check
                    && *at == index
                {
                    entry["ready"] = Value::Bool(false);
                    entry["check"] = refused.clone();
                }
                entry
            })
            .collect();
        let mut shown = json!({
            "summary": [format!("{} ({})", operation.label, bodies.len())],
            "items": items,
        });
        privacy::check_preview(&mut shown, employees).map_err(ToolFailure::new)?;
        if full {
            privacy::apply_full("", &mut shown).map_err(ToolFailure::new)?;
        } else {
            let unchanged = shown.clone();
            if privacy::minimize("", &mut shown).is_err() || shown != unchanged {
                return Err(ToolFailure::new(privacy::UNAVAILABLE));
            }
        }
        if check.is_some() {
            shown["apply"] = Value::Null;
            return Ok(shown);
        }
        let mut summary = Vec::new();
        for entry in shown["items"].as_array_mut().into_iter().flatten() {
            match summary_of(entry, None) {
                Some(lines) => summary.extend(lines),
                None => {
                    entry["ready"] = Value::Bool(false);
                    entry["check"] = json!({
                        "code": "summary_too_long",
                        "message": SUMMARY_TOO_LONG,
                        "hint": null,
                    });
                    check = Some((0, Value::Null));
                }
            }
        }
        if check.is_some() {
            shown["apply"] = Value::Null;
            return Ok(shown);
        }
        let write = json!({
            "method": "POST",
            "path": crate::stock::BATCH_PATH,
            "body": { "movements": bodies },
            "summary": summary,
        });
        let issued = self
            .state
            .api
            .post_json(
                identity,
                "/assistant/confirmations",
                &json!({ "tool": "preview_write", "items": [write] }),
            )
            .await?;
        shown["expires_at"] = issued["data"]["expires_at"].clone();
        shown["apply"] =
            json!({ "confirmation": issued["data"]["confirmation"], "items": [write] });
        Ok(shown)
    }

    pub async fn preview_write(
        &self,
        identity: &Identity,
        arguments: &Map<String, Value>,
    ) -> Result<Value, ToolFailure> {
        let items = items_of(arguments)?;
        let full = identity.scope.split(' ').any(|scope| scope == "full");
        let employees = self.employees(identity).await?;
        let mut prepared = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            prepared.push(
                self.prepare(identity, item, &employees)
                    .map_err(|message| ToolFailure::new(format!("Item {index}: {message}")))?,
            );
        }
        if prepared
            .iter()
            .any(|item| item.operation.id == crate::stock::BATCH_REGISTER)
        {
            return Err(ToolFailure::new(crate::stock::DIRECT));
        }
        let stocks = prepared
            .iter()
            .filter(|item| item.operation.id == crate::stock::REGISTER)
            .count();
        if stocks > 0 {
            if stocks < prepared.len() {
                return Err(ToolFailure::new(crate::stock::MIXED));
            }
            return self
                .preview_stock(identity, &prepared, &employees, full)
                .await;
        }
        if repeats_a_request(&prepared) {
            return Err(ToolFailure::new(SAME_REQUEST));
        }
        if prepared.len() > 1
            && prepared.iter().any(|item| {
                item.operation.id == crate::do_not_post::REPOST && item.body["post_anyway"] == true
            })
        {
            return Err(ToolFailure::new(ALONE));
        }
        let sensitive = |item: &Prepared| item.operation.class == Class::WriteS;
        if prepared.iter().any(sensitive)
            && prepared.len() > 1
            && !prepared
                .iter()
                .all(|item| sensitive(item) && enrichers::batches(&item.operation.id))
        {
            return Err(ToolFailure::new(ALONE));
        }
        if prepared.iter().any(sensitive)
            && prepared
                .iter()
                .any(|item| item.operation.id != prepared[0].operation.id)
        {
            return Err(ToolFailure::new(ALONE));
        }
        let mut writes = Vec::with_capacity(prepared.len());
        let mut shown = Vec::with_capacity(prepared.len());
        let mut enriched = Vec::with_capacity(prepared.len());
        let mut ready = true;
        let mut pins = Vec::with_capacity(prepared.len());
        let mut batch = Batch::default();
        for (index, item) in prepared.iter_mut().enumerate() {
            let at = |failure: ToolFailure| ToolFailure {
                status: failure.status,
                message: format!("Item {index}: {}", employees.masked(&failure.message)),
            };
            let operation = item.operation;
            if let Some(refusal) = enrichers::refused_early(&operation.id, &item.body) {
                return Err(at(ToolFailure::new(refusal)));
            }
            let (before, removed) = if enrichers::reads_before(&operation.id) {
                match self.before(identity, item, &employees).await.map_err(at)? {
                    Some(before) => (Some(before.record), before.removed),
                    None => (None, Vec::new()),
                }
            } else {
                (None, Vec::new())
            };
            if operation.id == "finance_title_update"
                && !full
                && before
                    .as_ref()
                    .is_some_and(|before| before["origin"] != "manual")
            {
                return Err(at(ToolFailure::new(ONLY_MANUAL)));
            }
            if matches!(operation.method.as_str(), "patch" | "put")
                && before
                    .as_ref()
                    .is_some_and(|before| privacy::replaces_mark(&item.body, before))
            {
                return Err(at(ToolFailure::new(privacy::MARKED)));
            }
            if (matches!(operation.method.as_str(), "patch" | "put")
                || matches!(
                    operation.id.as_str(),
                    "procurement_purchase_request_approve"
                        | "procurement_purchase_request_buy"
                        | "procurement_purchase_request_cancel"
                        | "procurement_purchase_request_choose"
                        | "procurement_purchase_request_mark"
                        | "procurement_purchase_request_reject"
                        | "procurement_purchase_request_undo_buy"
                        | "procurement_purchase_request_undo_choice"
                        | "procurement_purchase_request_unmark"
                ))
                && operation.body.as_ref().is_some_and(takes_version)
                && item.body.get("version").is_none_or(Value::is_null)
                && let Some(version) = before.as_ref().map(|before| before["version"].clone())
                && !version.is_null()
            {
                item.body["version"] = version;
            }
            let wants_version = operation
                .params
                .iter()
                .any(|param| param.location == "query" && param.name == "version");
            if wants_version
                && !item.query.iter().any(|(name, _)| name == "version")
                && let Some(version) = before
                    .as_ref()
                    .and_then(|before| before["version"].as_i64())
            {
                item.query.push(("version".to_owned(), version.to_string()));
            }
            let mut extra = self
                .enrich(
                    identity,
                    &employees,
                    operation,
                    &item.path_args,
                    &item.body,
                    before.as_ref(),
                    &mut batch,
                )
                .await
                .map_err(at)?;
            if let Some(body) = &extra.body {
                item.body = body.clone();
            }
            if extra.blocked.is_none() {
                extra.blocked =
                    enrichers::missing_reason(&operation.id, &item.body, before.as_ref());
            }
            let mut lines = Vec::new();
            match operation.delete {
                Delete::Soft if enrichers::shows_soft_removal(&operation.id) => {
                    lines.push(SOFT_REMOVED.to_owned());
                }
                Delete::Soft => {}
                Delete::Physical if enrichers::removes(&operation.id, &item.body) => {
                    lines.push(PHYSICAL_REMOVED.to_owned());
                }
                Delete::Physical => {}
                Delete::No => {}
            }
            lines.extend(enrichers::note(&operation.id).map(str::to_owned));
            lines.extend(enrichers::body_note(&operation.id, &item.body).map(str::to_owned));
            lines.extend(enrichers::incomplete_line(
                &operation.id,
                &item.body,
                before.as_ref(),
            ));
            lines.extend(enrichers::withdrawal_fee_line(
                &operation.id,
                &item.body,
                before.as_ref(),
            ));
            pins.push(extra.pinned.map(|pinned| 1 + lines.len() + pinned));
            lines.extend(extra.lines.iter().cloned());
            let touched = matches!(operation.method.as_str(), "patch" | "put");
            let before_shown = match (&before, touched) {
                (Some(Value::Object(record)), true) => Some(Value::Object(
                    item.body
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter(|(key, _)| key.as_str() != "version")
                        .map(|(key, _)| {
                            let value = if removed.contains(key) {
                                json!(privacy::MARK)
                            } else {
                                enrichers::saved_value(record, key)
                            };
                            (key.clone(), value)
                        })
                        .collect(),
                )),
                (Some(record), false) => Some(record.clone()),
                _ => None,
            };
            let mut entry = json!({
                "index": index,
                "operation_id": operation.id,
                "label": operation.label,
                "method": operation.method.to_uppercase(),
                "lines": lines,
            });
            if let Some(before) = before_shown {
                entry["before"] = before;
            }
            if item.body.as_object().is_some_and(|body| !body.is_empty()) {
                entry["after"] = item.body.clone();
            }
            for field in enrichers::hidden_fields(&operation.id) {
                for side in ["before", "after"] {
                    if let Some(shown) = entry[side].as_object_mut() {
                        shown.remove(*field);
                    }
                }
            }
            if !extra.detail.is_null() {
                entry["detail"] = extra.detail.clone();
            }
            if let Some(check) = &extra.blocked {
                entry["ready"] = Value::Bool(false);
                entry["check"] = check.clone();
                ready = false;
            }
            shown.push(entry);
            writes.push(json!({
                "method": operation.method.to_uppercase(),
                "path": with_query(&item.path, &item.query),
                "body": item.body,
            }));
            enriched.push(extra);
        }
        let mut summary: Vec<(String, usize)> = Vec::new();
        for item in &prepared {
            match summary
                .iter_mut()
                .find(|(label, _)| *label == item.operation.label)
            {
                Some((_, count)) => *count += 1,
                None => summary.push((item.operation.label.clone(), 1)),
            }
        }
        let mut summary: Vec<String> = match prepared
            .first()
            .and_then(|first| corrections::batch_lines(&first.operation.id, &batch))
        {
            Some(lines) => lines,
            None => summary
                .into_iter()
                .map(|(label, count)| format!("{label} ({count})"))
                .collect(),
        };
        if let Some(total) = prepared
            .first()
            .and_then(|first| enrichers::total_line(&first.operation.id, &enriched))
        {
            summary.push(total);
        }
        let mut shown = json!({ "summary": summary, "items": shown });
        privacy::check_preview(&mut shown, &employees).map_err(ToolFailure::new)?;
        if full {
            privacy::apply_full("", &mut shown).map_err(ToolFailure::new)?;
        } else {
            let unchanged = shown.clone();
            if privacy::minimize("", &mut shown).is_err() || shown != unchanged {
                return Err(ToolFailure::new(privacy::UNAVAILABLE));
            }
        }
        for ((write, entry), pinned) in writes
            .iter_mut()
            .zip(shown["items"].as_array_mut().into_iter().flatten())
            .zip(&pins)
        {
            match summary_of(entry, *pinned) {
                Some(summary) => write["summary"] = Value::Array(summary),
                None => {
                    entry["ready"] = Value::Bool(false);
                    entry["check"] = json!({
                        "code": "summary_too_long",
                        "message": SUMMARY_TOO_LONG,
                        "hint": null,
                    });
                    ready = false;
                }
            }
        }
        if !ready {
            shown["apply"] = Value::Null;
            return Ok(shown);
        }
        let issued = self
            .state
            .api
            .post_json(
                identity,
                "/assistant/confirmations",
                &json!({ "tool": "preview_write", "items": writes }),
            )
            .await?;
        if let Some(url) = issued["data"]["approval"]["url"].as_str() {
            for entry in shown["items"].as_array_mut().into_iter().flatten() {
                if let Some(lines) = entry["lines"].as_array_mut() {
                    lines.push(Value::String(enrichers::approval_line(url)));
                }
            }
            shown["approval"] = json!({ "required": true, "url": url });
        }
        shown["expires_at"] = issued["data"]["expires_at"].clone();
        shown["apply"] = json!({ "confirmation": issued["data"]["confirmation"], "items": writes });
        Ok(shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_types_required_fields_and_unknown_fields() {
        let schema = json!({
            "type": "object",
            "required": ["amount"],
            "properties": {
                "amount": { "type": "integer", "minimum": 1 },
                "note": { "type": ["string", "null"] },
                "kind": { "type": "string", "enum": ["a", "b"] },
            },
        });
        assert!(validate(&schema, &json!({ "amount": 5, "note": null }), "body").is_ok());
        assert!(validate(&schema, &json!({}), "body").is_err());
        assert!(validate(&schema, &json!({ "amount": "5" }), "body").is_err());
        assert!(validate(&schema, &json!({ "amount": 0 }), "body").is_err());
        assert!(validate(&schema, &json!({ "amount": 1, "kind": "c" }), "body").is_err());
        assert!(validate(&schema, &json!({ "amount": 1, "other": 1 }), "body").is_err());
    }

    #[test]
    fn an_unknown_field_is_refused_where_additional_properties_is_false_at_any_depth() {
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "name": { "type": "string" },
                "rows": { "type": "array", "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": { "kind": { "type": "string", "enum": ["member", "employee"] } },
                } },
            },
        });

        assert!(
            validate(
                &schema,
                &json!({ "name": "A", "rows": [{ "kind": "member" }] }),
                "body"
            )
            .is_ok()
        );
        assert_eq!(
            validate(&schema, &json!({ "name": "A", "extra": 1 }), "body"),
            Err("body: campo desconhecido extra.".to_owned())
        );
        assert_eq!(
            validate(
                &schema,
                &json!({ "rows": [{ "kind": "member", "who": "x" }] }),
                "body"
            ),
            Err("body.rows[0]: campo desconhecido who.".to_owned())
        );
        let empty = json!({ "type": "object", "additionalProperties": false });
        assert_eq!(
            validate(&empty, &json!({ "x": 1 }), "body"),
            Err("body: campo desconhecido x.".to_owned())
        );
    }

    #[test]
    fn additional_properties_true_accepts_and_a_schema_validates_the_extra_values() {
        let open = json!({ "type": "object", "additionalProperties": true,
            "properties": { "name": { "type": "string" } } });
        assert!(validate(&open, &json!({ "name": "A", "anything": [1, 2] }), "body").is_ok());

        let map = json!({ "type": "object", "properties": { "name": { "type": "string" } },
            "additionalProperties": { "type": "integer", "minimum": 0 } });
        assert!(validate(&map, &json!({ "name": "A", "milho": 3, "soja": 0 }), "body").is_ok());
        assert_eq!(
            validate(&map, &json!({ "milho": "3" }), "body"),
            Err("body.milho: tipo inválido, esperado integer.".to_owned())
        );
        assert_eq!(
            validate(&map, &json!({ "milho": -1 }), "body"),
            Err("body.milho: valor fora do limite.".to_owned())
        );

        let closed_by_default =
            json!({ "type": "object", "properties": { "name": { "type": "string" } } });
        assert!(validate(&closed_by_default, &json!({ "other": 1 }), "body").is_err());
        let free = json!({ "type": "object" });
        assert!(validate(&free, &json!({ "other": 1 }), "body").is_ok());
    }

    fn example(schema: &Value) -> Value {
        if let Some(first) = schema["enum"]
            .as_array()
            .and_then(|options| options.first())
        {
            return first.clone();
        }
        for key in ["oneOf", "anyOf"] {
            if let Some(options) = schema[key].as_array() {
                let option = options
                    .iter()
                    .find(|option| option["type"] != "null")
                    .or(options.first());
                return option.map(example).unwrap_or(Value::Null);
            }
        }
        let kind = match &schema["type"] {
            Value::String(kind) => kind.as_str(),
            Value::Array(kinds) => kinds
                .iter()
                .filter_map(Value::as_str)
                .find(|kind| *kind != "null")
                .unwrap_or("null"),
            _ if schema["properties"].is_object() => "object",
            _ => "",
        };
        match kind {
            "object" => Value::Object(
                schema["properties"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(name, property)| (name.clone(), example(property)))
                    .collect(),
            ),
            "array" => json!([example(&schema["items"])]),
            "integer" | "number" => {
                let low = schema["minimum"].as_i64().unwrap_or(1);
                json!(schema["maximum"].as_i64().map_or(low, |high| low.min(high)))
            }
            "boolean" => json!(true),
            "null" => Value::Null,
            "string" => json!(match schema["format"].as_str() {
                Some("uuid") => "0190a8a8-7b1c-7c3e-8f00-000000000001",
                Some("date") => "2026-11-12",
                Some("date-time") => "2026-11-12T10:00:00Z",
                _ => "x",
            }),
            _ => json!("x"),
        }
    }

    #[test]
    fn every_write_operations_full_example_body_still_passes_validation() {
        let catalog = crate::catalog::Catalog::embedded().unwrap();
        let mut checked = 0;
        let mut strict = 0;
        for operation in catalog
            .operations()
            .filter(|operation| operation.is_write())
        {
            let Some(schema) = &operation.body else {
                continue;
            };
            let body = example(schema);
            assert_eq!(
                validate(schema, &body, "body"),
                Ok(()),
                "{}: {body}",
                operation.id
            );
            checked += 1;
            if schema["additionalProperties"] == false {
                strict += 1;
                let mut extra = body.clone();
                extra["campo_inventado"] = json!(1);
                assert_eq!(
                    validate(schema, &extra, "body"),
                    Err("body: campo desconhecido campo_inventado.".to_owned()),
                    "{}",
                    operation.id
                );
            }
        }
        assert!(checked >= 100, "{checked}");
        assert!(strict >= 50, "{strict}");
    }

    #[test]
    fn an_unknown_field_inside_a_nullable_object_is_named_with_its_path() {
        let schema = json!({ "type": "object", "properties": { "action": { "oneOf": [
            { "type": "object", "additionalProperties": false,
              "properties": { "note": { "type": "string" } } },
            { "type": "null" },
        ] } } });

        assert!(validate(&schema, &json!({ "action": null }), "body").is_ok());
        assert!(validate(&schema, &json!({ "action": { "note": "x" } }), "body").is_ok());
        assert_eq!(
            validate(
                &schema,
                &json!({ "action": { "note": "x", "extra": 1 } }),
                "body"
            ),
            Err("body.action: campo desconhecido extra.".to_owned())
        );
        assert_eq!(
            validate(&schema, &json!({ "action": 5 }), "body"),
            Err("body.action: valor inválido.".to_owned())
        );
        let two = json!({ "oneOf": [
            { "type": "object", "additionalProperties": false, "properties": { "a": { "type": "string" } } },
            { "type": "object", "additionalProperties": false, "properties": { "b": { "type": "string" } } },
        ] });
        assert_eq!(
            validate(&two, &json!({ "c": "x" }), "body"),
            Err("body: valor inválido.".to_owned())
        );
    }

    #[test]
    fn a_long_unknown_field_name_is_cut_with_an_ellipsis_in_the_refusal() {
        let schema = json!({ "type": "object", "additionalProperties": false, "properties": {} });
        let long = "é".repeat(500);

        let message = validate(&schema, &json!({ long.clone(): 1 }), "body").unwrap_err();

        assert_eq!(
            message,
            format!(
                "body: campo desconhecido {}….",
                "é".repeat(ECHOED_NAME_CHARS)
            )
        );
        let map = json!({ "type": "object", "additionalProperties": { "type": "integer" } });
        let message = validate(&map, &json!({ long: "x" }), "body").unwrap_err();
        assert!(
            message.starts_with(&format!("body.{}…:", "é".repeat(ECHOED_NAME_CHARS))),
            "{message}"
        );
        let short = "a".repeat(ECHOED_NAME_CHARS);
        assert_eq!(
            validate(&schema, &json!({ short.clone(): 1 }), "body"),
            Err(format!("body: campo desconhecido {short}."))
        );
    }

    #[test]
    fn a_summary_that_fits_is_kept_whole() {
        let lines: Vec<String> = (0..40).map(|n| format!("linha {n}")).collect();
        assert_eq!(fit_summary(lines.clone(), None), Some(lines));
    }

    #[test]
    fn a_long_note_keeps_its_first_and_last_lines_and_says_how_many_went() {
        let data = json!({
            "operation": "issue", "environment": "production", "series": 1,
            "buyer_name": "João da Silva",
            "tax_rule": { "name": "Venda a produtor" },
            "document": {
                "recipient": { "document": "52998224725" },
                "items": [{ "description": "Milho", "quantity_grams": 1000, "unit_price": 1, "value": 1, "cfop": "5101", "ncm": "10059010" }],
                "installments": (1..=35).map(|n| json!({ "number": format!("{n:03}"), "due_on": "2026-12-01", "amount": 100 })).collect::<Vec<_>>(),
                "transport": { "mode": "no_freight" },
                "total": 3500,
                "additional_info": "Pedido 1",
            },
            "notes": ["Nota da regra."],
        });
        let (note, at) = enrichers::note_lines(enrichers::INVOICE_ISSUE, &data).unwrap();
        let mut lines = vec!["Emitir nota fiscal".to_owned()];
        lines.extend(note);
        let total = lines.len();
        assert!(total > 40, "{total}");

        let kept = fit_summary(lines.clone(), Some(1 + at)).unwrap();

        assert_eq!(kept.len(), 40);
        assert_eq!(kept[..4], lines[..4]);
        assert_eq!(kept[2], "Ambiente: produção. A nota tem valor fiscal.");
        assert_eq!(
            kept[3],
            "Em produção, a nota só é emitida com a sua confirmação."
        );
        assert!(kept.contains(&"Total: R$ 35,00".to_owned()), "{kept:?}");
        assert_eq!(
            kept.last().unwrap(),
            "Ao confirmar, a nota é enviada à SEFAZ."
        );
        assert!(kept.contains(&"Regra fiscal: Venda a produtor".to_owned()));
        assert!(kept.contains(&"Nota da regra.".to_owned()));
        let marker = format!("({} linhas omitidas)", total - 39);
        assert_eq!(
            kept.iter().filter(|line| **line == marker).count(),
            1,
            "{kept:?}"
        );
    }

    fn note(items: usize, installments: usize) -> (Vec<String>, Option<usize>) {
        note_described(items, installments, "Produto")
    }

    fn note_described(
        items: usize,
        installments: usize,
        description: &str,
    ) -> (Vec<String>, Option<usize>) {
        let data = json!({
            "operation": "issue", "environment": "production", "series": 1,
            "buyer_name": "João da Silva",
            "tax_rule": { "name": "Venda a produtor" },
            "document": {
                "recipient": { "document": "52998224725" },
                "items": (1..=items).map(|n| json!({ "description": format!("{description} {n}"), "quantity_grams": 1000, "unit_price": 1, "value": 1, "cfop": "5101", "ncm": "10059010" })).collect::<Vec<_>>(),
                "installments": (1..=installments).map(|n| json!({ "number": format!("{n:03}"), "due_on": "2026-12-01", "amount": 100 })).collect::<Vec<_>>(),
                "transport": { "mode": "no_freight" },
                "total": 987_654,
                "additional_info": "Pedido 1",
            },
            "notes": ["Nota da regra."],
        });
        let (note, at) = enrichers::note_lines(enrichers::INVOICE_ISSUE, &data).unwrap();
        let mut lines = vec!["Emitir nota fiscal".to_owned()];
        lines.extend(note);
        (lines, Some(1 + at))
    }

    fn omitted_lines(kept: &[String]) -> usize {
        kept.iter()
            .filter_map(|line| {
                line.strip_prefix('(')?
                    .strip_suffix(" linhas omitidas)")?
                    .parse::<usize>()
                    .ok()
            })
            .sum()
    }

    #[test]
    fn the_total_always_stays_with_many_installments_or_many_items() {
        for (items, installments) in [(1, 30), (60, 1), (45, 45), (3, 120)] {
            let (lines, at) = note(items, installments);
            assert!(lines.len() > 40);

            let kept = fit_summary(lines.clone(), at).unwrap();

            let label = format!("{items} itens, {installments} parcelas");
            assert!(kept.len() <= 40, "{label}");
            assert!(
                kept.iter().map(String::len).sum::<usize>() <= 8 * 1024,
                "{label}"
            );
            assert_eq!(kept[..4], lines[..4], "{label}");
            assert!(
                kept.contains(&"Total: R$ 9.876,54".to_owned()),
                "{label} {kept:?}"
            );
            assert_eq!(
                kept.last().unwrap(),
                "Ao confirmar, a nota é enviada à SEFAZ.",
                "{label}"
            );
            assert!(
                kept.contains(&"Regra fiscal: Venda a produtor".to_owned()),
                "{label}"
            );
            let shown = kept
                .iter()
                .filter(|line| !line.ends_with("linhas omitidas)"))
                .count();
            assert_eq!(shown + omitted_lines(&kept), lines.len(), "{label}");
            let total_at = kept
                .iter()
                .position(|line| line.starts_with("Total: "))
                .unwrap();
            let in_order: Vec<&String> = kept
                .iter()
                .filter(|line| !line.ends_with("linhas omitidas)"))
                .collect();
            let original: Vec<usize> = in_order
                .iter()
                .map(|line| {
                    lines
                        .iter()
                        .position(|candidate| candidate == *line)
                        .unwrap()
                })
                .collect();
            assert!(original.windows(2).all(|pair| pair[0] < pair[1]), "{label}");
            assert!(total_at > 3, "{label}");
        }
    }

    #[test]
    fn a_product_named_like_the_total_is_never_pinned_and_never_opens_a_line() {
        let (lines, at) = note_described(30, 1, "Total: R$ 1,00");
        assert!(lines.len() > 40);
        assert!(
            lines
                .iter()
                .filter(|line| line.contains("Total: R$ 1,00"))
                .all(|line| line.starts_with("Item "))
        );

        let kept = fit_summary(lines.clone(), at).unwrap();

        assert!(kept.len() <= 40);
        assert_eq!(kept[..4], lines[..4]);
        assert_eq!(kept[2], "Ambiente: produção. A nota tem valor fiscal.");
        assert_eq!(
            kept[3],
            "Em produção, a nota só é emitida com a sua confirmação."
        );
        assert!(kept.contains(&"Total: R$ 9.876,54".to_owned()), "{kept:?}");
        assert_eq!(
            kept.last().unwrap(),
            "Ao confirmar, a nota é enviada à SEFAZ."
        );
        assert!(kept.iter().any(|line| line.ends_with("linhas omitidas)")));
    }

    #[test]
    fn when_even_the_fixed_lines_do_not_fit_there_is_no_summary() {
        let huge = "é".repeat(999);
        let mut lines: Vec<String> = (0..45).map(|n| format!("{n} {huge}")).collect();
        lines[44] = format!("SEFAZ {huge}");

        assert_eq!(fit_summary(lines, Some(20)), None);
    }

    #[test]
    fn a_summary_over_8_kib_drops_middle_lines_and_clips_a_huge_one() {
        let mut lines = vec!["Emitir nota fiscal".to_owned(), "Para João".to_owned()];
        lines.extend((0..20).map(|n| format!("{n} {}", "é".repeat(400))));
        lines.push(format!("Informações adicionais: {}", "ç".repeat(5000)));
        lines.push("Ao confirmar, a nota é enviada à SEFAZ.".to_owned());

        let kept = fit_summary(lines.clone(), None).unwrap();

        assert!(kept.iter().map(String::len).sum::<usize>() <= 8 * 1024);
        assert!(kept.len() <= 40);
        assert_eq!(kept[..2], lines[..2]);
        assert_eq!(
            kept.last().unwrap(),
            "Ao confirmar, a nota é enviada à SEFAZ."
        );
        assert!(kept.iter().any(|line| line.ends_with("linhas omitidas)")));
        let info = kept
            .iter()
            .find(|line| line.starts_with("Informações"))
            .unwrap();
        assert!(info.ends_with('…') && info.chars().count() == 1001);
    }

    #[test]
    fn validates_nested_arrays() {
        let schema = json!({
            "type": "object",
            "properties": { "rows": { "type": "array", "items": { "type": "object", "required": ["n"], "properties": { "n": { "type": "integer" } } } } },
        });
        assert!(validate(&schema, &json!({ "rows": [{ "n": 1 }] }), "body").is_ok());
        assert!(validate(&schema, &json!({ "rows": [{}] }), "body").is_err());
    }

    fn assistant_over(classes: &str) -> Assistant {
        let doc = json!({ "paths": { "/widgets": { "post": {
            "operationId": "widgets_register",
            "tags": ["widgets"],
            "responses": { "200": { "description": "ok" } },
        } } } });
        let base = "http://127.0.0.1:1".parse().unwrap();
        Assistant {
            state: std::sync::Arc::new(crate::tools::State {
                api: crate::api::Api::new(&base, String::new()).unwrap(),
                catalog: crate::catalog::Catalog::from_openapi(
                    &doc,
                    crate::operations::Operations::parse(classes).unwrap(),
                ),
                limiter: crate::limits::Limiter::new(1, std::time::Duration::from_secs(60)),
                writes: crate::limits::Limiter::new(1, std::time::Duration::from_secs(60)),
                rejected: crate::limits::Rejected::default(),
                directory: crate::limits::Directory::default(),
                work: crate::shutdown::Work::default(),
                search_time: crate::api::TIMEOUT,
            }),
        }
    }

    fn full_identity() -> Identity {
        Identity {
            token: String::new(),
            user_id: uuid::Uuid::now_v7(),
            company_id: uuid::Uuid::now_v7(),
            connection_id: uuid::Uuid::now_v7(),
            scope: "full".to_owned(),
            companies: Default::default(),
        }
    }

    #[test]
    fn a_sensitive_write_without_an_enricher_is_not_available_yet() {
        let assistant = assistant_over("widgets_register write_s - Cadastrar widget\n");
        assert!(!enrichers::has("widgets_register"));
        let result = assistant.write_operation(&full_identity(), "widgets_register");
        assert_eq!(result.err(), Some(NOT_YET));
    }

    #[test]
    fn a_closed_operation_is_unknown_to_the_writes() {
        let assistant = assistant_over("widgets_register closed - Cadastrar widget\n");
        let result = assistant.write_operation(&full_identity(), "widgets_register");
        assert_eq!(result.err(), Some(UNKNOWN));
    }

    #[test]
    fn every_change_reads_the_record_it_changes_but_the_callers_own_name() {
        let catalog = Catalog::embedded().unwrap();
        let unread: Vec<&str> = catalog
            .reachable("full")
            .filter(|operation| operation.is_write() && changes(operation))
            .filter(|operation| {
                !enrichers::reads_before(&operation.id)
                    || current_read(&catalog, operation, "full").is_none()
            })
            .map(|operation| operation.id.as_str())
            .collect();
        assert_eq!(unread, [OWN_NAME]);
    }
}
